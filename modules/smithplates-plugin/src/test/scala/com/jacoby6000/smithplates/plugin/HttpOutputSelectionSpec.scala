package com.jacoby6000.smithplates.plugin

import com.jacoby6000.smithplates.plugin.codegentest.SmithyBuildTemplateRunner
import munit.FunSuite
import software.amazon.smithy.build.FileManifest
import software.amazon.smithy.build.PluginContext
import software.amazon.smithy.model.Model
import software.amazon.smithy.model.node.Node

import java.nio.file.Files
import scala.jdk.CollectionConverters.*

class HttpOutputSelectionSpec extends FunSuite {
  lazy val model: Model = Model
    .assembler()
    .discoverModels()
    .addUnparsedModel(
      "catalog.smithy",
      """$version: "2"
      |namespace catalog
      |use smithplates.codegen.http#httpService
      |@httpService service Catalog { version: "1", operations: [Put, ListItems] }
      |@tags(["write"]) @http(method: "POST", uri: "/items", code: 200)
      |operation Put { input: WriteInput }
      |structure WriteInput { @required item: shared#Item }
      |@readonly @tags(["read"]) @http(method: "GET", uri: "/items", code: 200)
      |operation ListItems { output: ReadOutput }
      |structure ReadOutput { item: shared#Item }
      |""".stripMargin
    )
    .addUnparsedModel(
      "shared.smithy",
      """$version: "2"
      |namespace shared
      |structure Item { @required @length(min: 1) name: String }
      |""".stripMargin)
    .assemble()
    .unwrap()

  def generate(outputs: String, namespacePackages: Boolean = true): Map[String, String] = {
    val dir = Files.createTempDirectory("smithplates-output-")
    try {
      val config  = s"""{"python":{"openTelemetry":{"enabled":true},"http":{
        "namespacePackages":$namespacePackages,"server":{},"client":{"mode":"both"},"outputs":[$outputs]}}}"""
      val context = PluginContext
        .builder()
        .model(model)
        .fileManifest(FileManifest.create(dir))
        .settings(Node.parse(config).expectObjectNode())
        .build()
      new SmithplatesBuildPlugin().execute(context)
      context.getFileManifest.getFiles.asScala.iterator.map { path =>
        dir.relativize(path).toString -> Files.readString(path)
      }.toMap
    } finally SmithyBuildTemplateRunner.internal.deleteRecursively(dir)
  }

  test("split roots reproduce combined output with unique ownership and unchanged imports") {
    val combined = generate("""{"sourceOutputDir":"all","testOutputDir":"test"}""", namespacePackages = false)
    val files    = generate("""
      {"targets":["client"],"services":["Catalog"],"sourceOutputDir":"client"},
      {"targets":["server"],"services":["catalog#Catalog"],"sourceOutputDir":"server"},
      {"targets":["models"],"namespaces":["catalog"],"sourceOutputDir":"models"},
      {"targets":["models"],"namespaces":["shared"],"sourceOutputDir":"shared"},
      {"targets":["runtime"],"sourceOutputDir":"runtime"}""")
    assert(files.contains("client/catalog/catalog/client/__init__.py"))
    assert(files.contains("server/catalog/catalog/apis/__init__.py"))
    assert(files.contains("models/catalog/catalog/model_validation.py"))
    assert(files("shared/shared/item.py").contains("_SmithplatesRequest"))
    assert(files.keys.filter(_.startsWith("runtime/")).forall(_.startsWith("runtime/smithplates/codegen/")))
    assert(files.contains("runtime/smithplates/codegen/_otel_server.py"))
    val joined   = files.map { case (path, text) => "all/" + path.dropWhile(_ != '/').drop(1) -> text }
    assertEquals(joined.size, files.size)
    assertEquals(joined, combined - "all/catalog/__init__.py")
  }

  test("route selection scopes handlers, registries, bindings and transitive model emission") {
    val files = generate("""{"sourceOutputDir":"out","testOutputDir":"tests","tags":["write"]}""")
    assert(files.contains("out/catalog/catalog/apis/write_api.py"))
    assert(files.contains("out/catalog/catalog/client/write_sync_client.py"))
    assert(files.contains("out/catalog/write_input.py"))
    assert(files.contains("out/shared/item.py"))
    assert(!files.keys.exists(_.contains("read_")))
    assert(!files.values.exists(text => text.contains("ListItems") || text.contains("ReadApi")))
    assert(generate("""{"targets":["server"],"tags":["missing"],"sourceOutputDir":"out"}""").isEmpty)
  }

  test("reject invalid or empty selectors rather than generating all targets") {
    List(
      """"targets":["unknown"]""",
      """"targets":["client"]""",
      """"targets":[]""",
      """"targets":["server"],"namespaces":["catalog"]""",
      """"tags":[]""",
      """"tags":[" "]"""
    ).foreach { selection =>
      val output = s"""{"sourceOutputDir":"out","testOutputDir":"tests",$selection}"""
      assert(
        SmithplatesSettings.parseJson(s"""{"python":{"http":{"server":{},"outputs":[$output]}}}""").isInvalid,
        selection)
    }
  }
}
