package com.jacoby6000.smithplates.plugin

import com.jacoby6000.smithplates.codegen.core.planning.OpenTelemetrySettings
import com.jacoby6000.smithplates.plugin.codegentest.SmithyBuildTemplateRunner
import munit.FunSuite
import software.amazon.smithy.build.FileManifest
import software.amazon.smithy.build.PluginContext
import software.amazon.smithy.model.Model
import software.amazon.smithy.model.node.Node

import java.nio.file.Files
import java.nio.file.Path
import scala.jdk.CollectionConverters.*

class OpenTelemetrySpec extends FunSuite {
  val outputs = """"outputs":[{"sourceOutputDir":"src/generated","testOutputDir":"tests"}]"""
  val enabled = """"openTelemetry":{"enabled":true}"""
  val sql     = s""""sql":{"sqlite":{"enable":true,"migrationLocation":"migrations"},$outputs}"""
  val http    = s""""http":{"server":{},"client":{},$outputs}"""

  test("signals inherit independently before applying the target switch") {
    val settings = SmithplatesSettings
      .parseJson(s"""{"python":{
      "openTelemetry":{"enabled":true,"traces":false},
      "http":{"server":{"openTelemetry":{"metrics":false}},
              "client":{"openTelemetry":{"traces":true,"metrics":false}},$outputs},
      "sql":{"openTelemetry":{},$outputs}
    }}""")
      .fold(errors => fail(errors.toString), identity)
    val target   = settings.http.get.languageTargets("python").target
    assertEquals(target.server.get.openTelemetry, OpenTelemetrySettings())
    assertEquals(target.client.get.openTelemetry, OpenTelemetrySettings(traces = true))
    assertEquals(settings.sql.get.languageTargets("python").target.openTelemetry, OpenTelemetrySettings(metrics = true))
  }

  test("invalid values and unsupported locations identify the offending setting") {
    List(
      """{"openTelemetry":{}}"""                                                        -> "openTelemetry",
      """{"typescript":{"openTelemetry":{}}}"""                                         -> "typescript.openTelemetry",
      s"""{"rust":{"http":{"client":{$enabled},$outputs}}}"""                           -> "rust.http.client.openTelemetry",
      """{"python":{"openTelemetry":null}}"""                                           -> "python.openTelemetry",
      """{"python":{"openTelemetry":{"enabled":1}}}"""                                  -> "python.openTelemetry.enabled",
      """{"python":{"openTelemetry":{"logs":true}}}"""                                  -> "python.openTelemetry.logs",
      s"""{"python":{"http":{$enabled,"server":{},$outputs}}}"""                        -> "python.http.openTelemetry",
      s"""{"python":{"http":{"server":{"openTelemetry":false},$outputs}}}"""            -> "python.http.server.openTelemetry",
      s"""{"python":{"http":{"client":{"openTelemetry":{"metrics":null}},$outputs}}}""" -> "python.http.client.openTelemetry.metrics",
      s"""{"python":{"sql":{"sqlite":{$enabled},$outputs}}}"""                          -> "python.sql.sqlite.openTelemetry",
      s"""{"python":{"sql":{"outputs":[{$enabled}]}}}"""                                -> "python.sql.outputs[0].openTelemetry",
      s"""{"python":{"sql":{"openTelemetry":{"traces":"true"},$outputs}}}"""            -> "python.sql.openTelemetry.traces"
    ).foreach { case (json, path) =>
      SmithplatesSettings
        .parseJson(json)
        .fold(
          errors => assert(errors.toList.exists(_.message.contains(s"smithplates.$path")), errors.toString),
          _ => fail(s"accepted $json")
        )
    }
  }

  lazy val model: Model = Model
    .assembler()
    .discoverModels()
    .disableValidation()
    .addImport("templates/python/tests/sql-derive-select-one-only/smithy/smithy-files.smithy")
    .addUnparsedModel(
      "catalog.smithy",
      """$version: "2"
      |namespace catalog
      |use smithplates.codegen.http#httpService
      |@httpService service Catalog { version: "1", operations: [Get] }
      |@tags(["items"]) @http(method: "GET", uri: "/items", code: 200)
      |operation Get { output: Output }
      |structure Output { value: String }
      |""".stripMargin
    )
    .assemble()
    .unwrap()

  def withContext[A](config: String)(run: (Path, PluginContext) => A): A = {
    val dir = Files.createTempDirectory("smithplates-telemetry-")
    try {
      val context = PluginContext
        .builder()
        .model(model)
        .fileManifest(FileManifest.create(dir))
        .settings(Node.parse(s"""{"python":{$config}}""").expectObjectNode())
        .build()
      run(dir, context)
    } finally SmithyBuildTemplateRunner.internal.deleteRecursively(dir)
  }

  def generate(config: String): Map[String, String] = withContext(config) { (dir, context) =>
    new SmithplatesBuildPlugin().execute(context)
    context.getFileManifest.getFiles.asScala.iterator.map { path =>
      dir.relativize(path).toString -> Files.readString(path)
    }.toMap
  }

  val common = Set("_otel.py")
  val client = common ++ Set("_otel_http.py", "_otel_websocket.py")
  val server = client + "_otel_server.py"
  val db     = common ++ Set("_otel_db.py", "_otel_db_metrics.py")

  def checkHelpers(files: Map[String, String], root: String, expected: Set[String]): Unit = {
    val prefix  = s"$root/smithplates/codegen/"
    val helpers = files.filter { case (path, _) => path.startsWith(root + "/") && path.contains("/_otel") }
    assertEquals(helpers.keySet, expected.map(prefix + _))
    expected.foreach { name =>
      val resource = getClass.getResourceAsStream(s"/python/src/telemetry/$name")
      try
        assertEquals(files(prefix + name), new String(resource.readAllBytes(), java.nio.charset.StandardCharsets.UTF_8))
      finally resource.close()
    }
  }

  test("enabled server, client and SQL emit only their own verbatim helpers") {
    List(
      (s""""http":{"server":{},$outputs}""", server, "_otel_server"),
      (s""""http":{"client":{},$outputs}""", client, "_otel"),
      (sql, db, "_otel_db"),
      (s"$http,$sql", server ++ db, "_otel_server")
    ).foreach { case (config, helpers, imported) =>
      val files = generate(s"$enabled,$config")
      checkHelpers(files, "src/generated", helpers)
      assert(files.values.exists(_.contains(s"from generated.smithplates.codegen import $imported")))
    }
  }

  test("target opt-in, distinct roots and unmatched service filters") {
    def separateSql(services: String) = s""""sql":{$enabled,"rootNamespace":"",
      "sqlite":{"enable":true,"migrationLocation":"migrations"},
      "outputs":[{"sourceOutputDir":"db","testOutputDir":"tests","services":[$services]}]}"""
    val separate                      = separateSql("")
    val files                         = generate(s"""$separate,"http":{"client":{$enabled},"server":{},$outputs}""")
    checkHelpers(files, "src/generated", client)
    checkHelpers(files, "db", db)
    assert(files.values.exists(_.contains("from smithplates.codegen import _otel_db")))
    val noMatch                       = generate(separateSql("\"Missing\""))
    checkHelpers(noMatch, "db", Set.empty)
    val unmatchedHttp                 = generate(s"""$enabled,"http":{"server":{},"outputs":[
      {"sourceOutputDir":"src/generated","testOutputDir":"tests","services":["Missing"]}]}""")
    checkHelpers(unmatchedHttp, "src/generated", Set.empty)
  }

  test("disabled targets and empty signal sets preserve every generated byte") {
    val original = generate(s"$http,$sql")
    assert(!original.values.exists(_.contains("_otel")))
    val disabled = s"""$enabled,
      "http":{"server":{"openTelemetry":{"enabled":false}},
              "client":{"openTelemetry":{"traces":false,"metrics":false}},$outputs},
      "sql":{"openTelemetry":{"enabled":false},"sqlite":{"enable":true,"migrationLocation":"migrations"},$outputs}"""
    assertEquals(generate(disabled), original)
  }

  test("the shared tracker accepts identical bytes and rejects conflicts before overwriting") {
    withContext(http) { (dir, context) =>
      val tracker = new SmithplatesBuildPlugin.internal.PathCollisionTracker
      val path    = "smithplates/codegen/_otel.py"
      tracker.writeArtifact(context, "sql", path, "shared")
      tracker.writeArtifact(context, "server", path, "shared")
      intercept[IllegalArgumentException](tracker.writeArtifact(context, "client", path, "other"))
      assertEquals(Files.readString(dir.resolve(path)), "shared")
    }
  }
}
