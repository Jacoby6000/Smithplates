package com.jacoby6000.smithplates.plugin

import com.jacoby6000.smithplates.plugin.codegentest.SmithyBuildTemplateRunner
import munit.FunSuite
import software.amazon.smithy.build.FileManifest
import software.amazon.smithy.build.PluginContext
import software.amazon.smithy.model.Model
import software.amazon.smithy.model.node.Node
import software.amazon.smithy.model.shapes.ModelSerializer

import java.io.ByteArrayInputStream
import java.nio.charset.StandardCharsets
import java.nio.file.Files
import java.nio.file.Path
import scala.jdk.CollectionConverters.*
import scala.util.Using

class SmithplatesRunSpec extends FunSuite {
  lazy val model: Model = Model
    .assembler()
    .discoverModels()
    .addUnparsedModel(
      "catalog.smithy",
      """$version: "2"
      |namespace catalog
      |use smithplates.codegen.http#httpService
      |@httpService service Catalog { version: "1", operations: [Read] }
      |@readonly @tags(["items"]) @http(method: "GET", uri: "/items", code: 200)
      |operation Read { output: Item }
      |structure Item { @required name: String }
      |""".stripMargin
    )
    .assemble()
    .unwrap()

  val settings = """{"typescript":{"http":{"client":{"httpLibrary":"fetch"},
    "outputs":[{"sourceOutputDir":"src","testOutputDir":"tests","services":["catalog#Catalog"]}]}}}"""

  def projection(prelude: Boolean): String =
    Node.printJson(ModelSerializer.builder().includePrelude(prelude).build().serialize(model))

  def withProject(test: (Path, Path) => Unit): Unit = {
    val project = Files.createTempDirectory("smithplates-run-")
    try test(project, Files.createDirectory(project.resolve("artifact")))
    finally SmithyBuildTemplateRunner.internal.deleteRecursively(project)
  }

  def files(root: Path): Map[String, String] = Using.resource(Files.walk(root)) { paths =>
    paths
      .iterator()
      .asScala
      .filter(p => Files.isRegularFile(p))
      .map { p =>
        root.relativize(p).toString -> Files.readString(p)
      }
      .toMap
  }

  def runPlugin(project: Path, output: Path, json: String, config: String): Unit = {
    val path  = Files.writeString(project.resolve("client settings.json"), config)
    val input = new ByteArrayInputStream(json.getBytes(StandardCharsets.UTF_8))
    SmithplatesRun.internal.execute(List(path.getFileName.toString), input, project, output)
  }

  List(false, true).foreach { prelude =>
    test(s"run generates the same client as the in-process plugin (sendPrelude=$prelude)") {
      withProject { (project, output) =>
        val expected = Files.createDirectory(project.resolve("in-process"))
        val context  = PluginContext
          .builder()
          .model(model)
          .settings(Node.parse(settings).expectObjectNode())
          .fileManifest(FileManifest.create(expected))
          .build()
        new SmithplatesBuildPlugin().execute(context)
        runPlugin(project, output, projection(prelude), settings)
        assert(files(expected).nonEmpty)
        assertEquals(files(output), files(expected))
      }
    }
  }

  test("reject missing settings argument before reading stdin") {
    withProject { (project, output) =>
      val error = intercept[IllegalArgumentException] {
        SmithplatesRun.internal.execute(Nil, new ByteArrayInputStream(Array.emptyByteArray), project, output)
      }
      assert(error.getMessage.contains("usage:"))
    }
  }

  test("reject malformed projected JSON") {
    withProject { (project, output) =>
      val error = intercept[RuntimeException](runPlugin(project, output, "{", settings))
      assert(error.getMessage.contains("projection.json"), error.getMessage)
      assert(files(output).isEmpty)
    }
  }

  test("report plugin settings validation failures") {
    withProject { (project, output) =>
      val error =
        intercept[IllegalArgumentException](runPlugin(project, output, projection(false), """{"unknown":{}}"""))
      assert(error.getMessage.contains("validation"), error.getMessage)
      assert(files(output).isEmpty)
    }
  }

  test("a projection without services fails instead of silently succeeding") {
    withProject { (project, output) =>
      val empty = """{"smithy":"2.0","shapes":{}}"""
      val error = intercept[IllegalStateException](runPlugin(project, output, empty, settings))
      assert(error.getMessage.contains("No files generated"), error.getMessage)
    }
  }
}
