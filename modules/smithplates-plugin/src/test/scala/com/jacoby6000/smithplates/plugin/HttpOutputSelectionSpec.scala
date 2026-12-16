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
  lazy val model: Model            = catalog("")
  def catalog(auth: String): Model = Model
    .assembler()
    .discoverModels()
    .addUnparsedModel(
      "catalog.smithy",
      s"""$$version: "2"
      |namespace catalog
      |use smithplates.codegen.http#httpService
      |$auth @httpService service Catalog { version: "1", operations: [Put, ListItems] }
      |@tags(["write"]) @http(method: "POST", uri: "/items", code: 200)
      |operation Put { input: WriteInput }
      |structure WriteInput { @required item: shared#Item }
      |@auth([]) @readonly @tags(["read"]) @http(method: "GET", uri: "/items", code: 200)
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

  def generate(
      outputs: String,
      packaging: String = """"namespacePackages":true,""",
      input: Model = model,
      targets: String = """"server":{},"client":{"mode":"both"}"""): Map[String, String] = {
    val dir = Files.createTempDirectory("smithplates-output-")
    try {
      val config  = s"""{"python":{"openTelemetry":{"enabled":true},"http":{
        $packaging$targets,"outputs":[$outputs]}}}"""
      val context = PluginContext
        .builder()
        .model(input)
        .fileManifest(FileManifest.create(dir))
        .settings(Node.parse(config).expectObjectNode())
        .build()
      new SmithplatesBuildPlugin().execute(context)
      context.getFileManifest.getFiles.asScala.iterator.map { path =>
        dir.relativize(path).toString -> Files.readString(path)
      }.toMap
    } finally SmithyBuildTemplateRunner.internal.deleteRecursively(dir)
  }

  test("auth validation sees runtime overrides in combined and split server outputs") {
    val input   = catalog("@httpBearerAuth")
    val server  = """"server":{"additionalTemplatesDirectory":"classpath:python/selection/auth"}"""
    val runtime = """{"targets":["runtime"],"tags":["read"],"sourceOutputDir":"runtime"}"""
    assert(
      generate(runtime, input = input, targets = server).contains("runtime/smithplates/codegen/http/server_auth.py"))
    List(
      """{"sourceOutputDir":"all","testOutputDir":"tests"}""",
      s"""{"targets":["server","models"],"tags":["write"],"sourceOutputDir":"server"},$runtime"""
    ).foreach { outputs =>
      val error = intercept[IllegalArgumentException](generate(outputs, input = input, targets = server))
      assert(error.getMessage.contains("authenticated REST operation 'Put'"), error.getMessage)
    }
  }

  test("combined and split client outputs reject duplicate telemetry IDs") {
    val client = """"client":{"additionalTemplatesDirectory":"classpath:python/selection/duplicate"}"""
    List(
      """{"sourceOutputDir":"all","testOutputDir":"tests"}""",
      """{"targets":["client"],"sourceOutputDir":"client"},{"targets":["runtime"],"sourceOutputDir":"runtime"}"""
    ).foreach { outputs =>
      val error = intercept[IllegalArgumentException](generate(outputs, packaging = "", targets = client))
      assert(error.getMessage.contains("Duplicate codegen output id: python.telemetry.core"), error.getMessage)
    }
  }

  List(
    "httpx"  -> "Unknown codegen output override id: missing",
    "httpx2" -> "Codegen output variant cannot override itself"
  ).foreach { case (library, message) =>
    test(s"combined and models-only client outputs reject invalid overrides: $message") {
      val client = s""""client":{"templateDirectory":"classpath:python/selection/invalid","httpLibrary":"$library"}"""
      List(
        """{"sourceOutputDir":"all","testOutputDir":"tests"}""",
        """{"targets":["models"],"sourceOutputDir":"models"}"""
      ).foreach { outputs =>
        val error = intercept[IllegalArgumentException](generate(outputs, packaging = "", targets = client))
        assert(error.getMessage.contains(message), error.getMessage)
      }
    }
  }

  test("combined and models-only outputs reject invalid operation filters unless overridden") {
    val client = """"client":{"templateDirectory":"classpath:python/selection"}"""
    List(
      """{"sourceOutputDir":"all","testOutputDir":"tests"}""",
      """{"targets":["models"],"sourceOutputDir":"models"}"""
    ).foreach { outputs =>
      val error = intercept[IllegalArgumentException](generate(outputs, packaging = "", targets = client))
      assert(error.getMessage.contains("Operation bindings do not support kind filter"), error.getMessage)
    }
  }

  test("tag misses validate the composed deck and emit no files with or without explicit targets") {
    val client = """"client":{"templateDirectory":"classpath:python/selection"}"""
    List("", """"targets":["client"],""").foreach { selector =>
      val output = s"""{$selector"tags":["missing"],"sourceOutputDir":"out","testOutputDir":"tests"}"""
      val error  = intercept[IllegalArgumentException](generate(output, packaging = "", targets = client))
      assert(error.getMessage.contains("Operation bindings do not support kind filter"), error.getMessage)
      assert(generate(output, packaging = "", targets = """"client":{}""").isEmpty)
    }
  }

  test("namespacePackages requires exact case and a boolean when present") {
    val outputs = """{"sourceOutputDir":"all","testOutputDir":"tests"}"""
    List(""""NamespacePackages":true,""", """"namespacePackages":null,""", """"namespacePackages":"true",""").foreach {
      field =>
        val error = intercept[IllegalArgumentException](generate(outputs, packaging = field))
        assert(error.getMessage.contains("failed validation"), error.getMessage)
    }
  }

  test("split decks inherit root ownership and resolve additional helpers relative to their deck") {
    val client   = """"client":{"templateDirectory":"classpath:python/selection",
      "additionalTemplatesDirectory":"classpath:python/selection/extra/"}"""
    val combined = generate("""{"sourceOutputDir":"all","testOutputDir":"tests"}""", targets = client)
    val split    = generate(
      """
      {"targets":["client"],"sourceOutputDir":"client"},
      {"targets":["runtime"],"sourceOutputDir":"runtime"},
      {"targets":["models"],"sourceOutputDir":"models"}""",
      targets = client
    )
    assertEquals(split("runtime/replacement.py").trim, "# client")
    assertEquals(split("models/model.py").trim, "# model")
    assert(split("models/catalog/catalog/helpers/__init__.py").contains("# helper initializer"))
    assertEquals(split("client/client.py").trim, "# client")
    assert(!combined.keys.exists(Set("all/base.py", "all/variant.py", "all/init.py", "all/initializer.py")))
    val joined   = split.map { case (path, text) => "all" + path.dropWhile(_ != '/') -> text }
    assertEquals(joined.size, split.size)
    assertEquals(joined, combined)
    val tagged   = generate("""{"targets":["client"],"tags":["write"],"sourceOutputDir":"out"}""", targets = client)
    assertEquals(
      tagged.keySet.filter(_.startsWith("out/entries/")),
      Set("out/entries/write_input.py", "out/entries/item.py"))
  }

  test("split roots isolate package overrides and retain side defaults") {
    val files = generate(
      """
      {"targets":["client"],"packageName":"first","sourceOutputDir":"a"},
      {"targets":["client"],"packageName":"second","sourceOutputDir":"b"},
      {"targets":["client","server"],"sourceOutputDir":"c"}""",
      targets = """"client":{"packageName":"sdk"},"server":{"packageName":"api"}"""
    )
    assert(files("a/catalog/catalog/client/client_response.py").contains("from first.catalog.model_validation import"))
    assert(files("b/catalog/catalog/client/client_response.py").contains("from second.catalog.model_validation import"))
    assert(files("c/catalog/catalog/client/client_response.py").contains("from sdk.catalog.model_validation import"))
    assert(files("c/catalog/catalog/api_response.py").contains("from api.catalog.operation_bindings import"))
  }

  test("split roots reproduce combined output with unique ownership and unchanged imports") {
    val combined = generate("""{"sourceOutputDir":"all","testOutputDir":"test"}""", packaging = "")
    assert(combined.contains("all/catalog/__init__.py"))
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
    val files  = generate("""{"sourceOutputDir":"out","testOutputDir":"tests","tags":["write"]}""")
    assert(files.contains("out/catalog/catalog/apis/write_api.py"))
    assert(files.contains("out/catalog/catalog/client/write_sync_client.py"))
    assert(files.contains("out/catalog/write_input.py"))
    assert(files.contains("out/shared/item.py"))
    assert(!files.keys.exists(_.contains("read_")))
    assert(!files.values.exists(text => text.contains("ListItems") || text.contains("ReadApi")))
    val server = generate("""{"targets":["server"],"tags":["write"],"sourceOutputDir":"out"}""")
    assertEquals(server("out/catalog/catalog/apis/write_api.py"), files("out/catalog/catalog/apis/write_api.py"))
    assert(!server.contains("out/shared/item.py"))
    assert(generate("""{"targets":["server"],"tags":["missing"],"sourceOutputDir":"out"}""").isEmpty)
  }

  test("null and mis-cased selectors fail before generation even with both directories configured") {
    List("targets" -> "client", "namespaces" -> "catalog", "tags" -> "write").foreach { case (key, value) =>
      val target = if (key == "namespaces") """"targets":["models"],""" else ""
      List(s""""$key":null""", s""""${key.capitalize}":["$value"]""").foreach { selector =>
        val error = intercept[IllegalArgumentException] {
          generate(s"""{"sourceOutputDir":"out","testOutputDir":"tests",$target$selector}""")
        }
        assert(error.getMessage.toLowerCase.contains(key), error.getMessage)
      }
    }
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
