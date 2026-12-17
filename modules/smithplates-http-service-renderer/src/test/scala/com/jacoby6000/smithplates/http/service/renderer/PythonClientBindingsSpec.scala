package com.jacoby6000.smithplates.http.service.renderer

import com.jacoby6000.smithplates.codegen.core.planning.OpenTelemetrySettings
import com.jacoby6000.smithplates.http.HttpTestModelLoader
import com.jacoby6000.smithplates.http.service.renderer.HttpServiceCodegenRendererSpec.internal.*
import munit.FunSuite

class PythonClientBindingsSpec extends FunSuite {
  val model = HttpTestModelLoader.assemble(
    "bindings.smithy" ->
      """$version: "2"
        |namespace example
        |use smithplates.codegen.http#httpService
        |use smithplates.codegen.http#explicitNull
        |use smithplates.codegen.http#jsonRoot
        |use smithplates.codegen.http#multipartFile
        |use smithplates.codegen.http#emptySuccess
        |use smithplates.codegen.http#omitUnset
        |
        |@httpService service Catalog { version: "1", operations: [Browse, Upload, Edit] }
        |@readonly @tags(["items"]) @http(method: "GET", uri: "/items")
        |@emptySuccess
        |operation Browse {
        |    input := {
        |        @httpQuery("limit") limit: Integer = 10
        |    }
        |    output: Page
        |}
        |structure Page { @jsonRoot @required @jsonName("item-list") results: Items }
        |list Items { member: Item }
        |structure Item { @required label: String }
        |
        |@tags(["items"]) @http(method: "POST", uri: "/upload")
        |operation Upload {
        |    input := {
        |        @required @httpQuery("name") fileName: String
        |        @required @httpPayload @multipartFile("fileName") archive: Archive
        |    }
        |    output := { @httpHeader("ETag") tag: String, @required @httpPayload data: Item }
        |}
        |@mediaType("application/zip") blob Archive
        |
        |@tags(["items"]) @http(method: "PATCH", uri: "/items")
        |@omitUnset
        |operation Edit {
        |    input := { @httpQuery("mode") mode: String, @required @httpPayload change: Change }
        |}
        |structure Change { @required record: Record }
        |structure Record {
        |    @explicitNull key: String
        |    enabled: Boolean = true
        |}
        |""".stripMargin)

  for (library <- List("httpx", "httpx2"))
    test(s"$library binds sync and async request bodies and alternate responses") {
      val base     = clientSettings("python", library)
      val keys     = List(library, s"$library.sync")
      val settings = base.copy(
        enabledFrameworkKeys = keys,
        artifacts = HttpClientCodegenApiArtifacts.forEnabledLibraries(base.templateDirectory, keys) ++
          HttpServiceCodegenApiArtifacts.sharedModels(base.resolvedModelTemplateDirectory),
        openTelemetry = OpenTelemetrySettings(metrics = true)
      )
      val files    = HttpServiceCodegenRenderer
        .render(model, settings)
        .fold(errors => fail(errors.toString), _.map(file => file.relativePath.split('/').last -> file.content).toMap)
      val response = files("client_response.py")
      assert(response.contains(""""Page": "item-list""""))
      assert(response.contains(""""UploadOutput": "data""""))
      assert(response.contains("""request.headers.get("content-length")"""))
      assert(files("operation_bindings.py").contains("""ResponseVariantBinding("__empty__", 204, None)"""))
      List("items_client.py", "items_sync_client.py").foreach { name =>
        val client = files(name)
        assert(client.contains("limit: int | None = None,"))
        assert(client.contains(") -> Page | None:"))
        assert(client.contains("""files={"archive": (file_name, archive, "application/zip")}"""))
        assert(client.contains("_prepare_request(_observation, request, multipart=True)"))
        assert(client.contains("mode: str | None,"))
        assert(client.contains("exclude=_body_exclusions(change), exclude_unset=True"))
      }
    }
}
