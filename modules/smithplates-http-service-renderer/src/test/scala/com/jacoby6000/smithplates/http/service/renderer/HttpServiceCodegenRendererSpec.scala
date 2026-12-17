package com.jacoby6000.smithplates.http.service.renderer

import cats.data.Validated
import com.jacoby6000.smithplates.http.HttpTestModelLoader
import munit.FunSuite

class HttpServiceCodegenRendererSpec extends FunSuite {
  test("standalone renders validate the full deck for matching and missing tags") {
    import HttpServiceCodegenRendererSpec.internal.*
    val model    = HttpTestModelLoader.assemble("auth.smithy" -> authModel)
    val renderer = new HttpServiceCodegenRenderer(model)
    val client   = clientSettings("python", "httpx")
    for {
      tag      <- List("auth", "missing")
      selected <- List(None, Some(client.artifacts.map(_.id).toSet))
    } {
      val settings = client.copy(tagFilter = Set(tag), selectedArtifactIds = selected)
      val invalid  = settings.copy(artifacts = client.artifacts ++ client.artifacts)
      List(renderer.render(invalid), HttpServiceCodegenRenderer.render(model, invalid)).foreach {
        case Validated.Invalid(errors) => assert(errors.head.message.contains("Duplicate codegen output id"))
        case Validated.Valid(_)        => fail(s"accepted duplicate output IDs for $tag, selected=${selected.isDefined}")
      }
      List(renderer.render(settings), HttpServiceCodegenRenderer.render(model, settings)).foreach { result =>
        assertEquals(result.fold(errors => fail(errors.toString), _.nonEmpty), tag == "auth")
      }
    }
  }

  test("standalone selection only plans auth bindings from the checked deck") {
    import HttpServiceCodegenRendererSpec.internal.*
    import com.jacoby6000.smithplates.codegen.core.planning.CodegenOutput.CodegenTemplateBindingOutput
    import com.jacoby6000.smithplates.codegen.core.planning.OutputId
    val model       = HttpTestModelLoader.assemble("auth.smithy" -> authModel)
    val renderer    = new HttpServiceCodegenRenderer(model)
    val client      = clientSettings("python", "httpx")
    val auth        = client.artifacts.collectFirst {
      case t: CodegenTemplateBindingOutput if t.id == OutputId("python.http.client.auth") => t
    }.get
    val replacement = auth.copy(id = OutputId("custom.auth"), overrides = Some(auth.id))
    val selected    = client.copy(selectedArtifactIds = Some(Set(auth.id, replacement.id)))
    List(renderer.render(selected), HttpServiceCodegenRenderer.render(model, selected)).foreach { result =>
      val files = result.fold(errors => fail(errors.toString), identity)
      assertEquals(files.map(_.relativePath.split('/').last), List("client_auth.py"))
    }
    val overridden  = client.copy(artifacts = client.artifacts :+ replacement, selectedArtifactIds = Some(Set(auth.id)))
    List(renderer.render(overridden), HttpServiceCodegenRenderer.render(model, overridden)).foreach {
      case Validated.Invalid(errors) =>
        assert(errors.exists(_.message.contains("authenticated REST operation 'Required'")))
      case Validated.Valid(_)        => fail("selection hid an auth override in the full deck")
    }
  }

  test("one renderer preserves standalone conventions across language roots") {
    import HttpServiceCodegenRendererSpec.internal.*
    val model    = HttpTestModelLoader.assemble("auth.smithy" -> authModel)
    val renderer = new HttpServiceCodegenRenderer(model)
    List(clientSettings("python", "httpx"), clientSettings("typescript", "fetch")).foreach { settings =>
      val expected = HttpServiceCodegenRenderer.render(model, settings).fold(errors => fail(errors.toString), identity)
      assertEquals(renderer.render(settings).fold(errors => fail(errors.toString), identity), expected)
    }
  }

  test("standalone Python decks render model validation without shared models or an explicit models root") {
    import HttpServiceCodegenRendererSpec.internal.*
    val model  = HttpTestModelLoader.assemble("auth.smithy" -> authModel)
    val client = HttpServiceCodegenSettings(
      templateDirectory = PythonClientTemplateDirectory,
      defaultFrameworkKey = "httpx",
      enabledFrameworkKeys = List("httpx"),
      artifacts = HttpClientCodegenApiArtifacts.forEnabledLibraries(PythonClientTemplateDirectory, List("httpx")),
      rootNamespace = RootNamespace,
      emitModels = false
    )
    val server = client.copy(
      templateDirectory = PythonServerTemplateDirectory,
      defaultFrameworkKey = "fastapi",
      enabledFrameworkKeys = List("fastapi"),
      artifacts = HttpServiceCodegenApiArtifacts.forEnabledFrameworks(
        PythonServerTemplateDirectory,
        PythonModelsTemplateDirectory,
        List("fastapi"),
        emitModels = false)
    )
    List(client, server).foreach { settings =>
      val files = HttpServiceCodegenRenderer.render(model, settings).fold(errors => fail(errors.toString), identity)
      assert(files.exists(_.relativePath.endsWith("/model_validation.py")))
    }
    assertEquals(client.copy(modelTemplateDirectory = Some("explicit")).resolvedModelTemplateDirectory, "explicit")
    assertEquals(client.copy(templateDirectory = "custom").resolvedModelTemplateDirectory, "custom")
  }

  test("FastAPI validation spans route filters and isolates settings on one renderer") {
    val model                                      = HttpTestModelLoader.assemble(
      "validation.smithy" ->
        """$version: "2"
          |namespace example
          |use smithplates.codegen.http#httpService
          |@httpService service Catalog { version: "1", operations: [Read, Write] }
          |@readonly @tags(["read"]) @http(method: "GET", uri: "/items")
          |operation Read { output: Result }
          |structure Result { item: Item }
          |@tags(["write"]) @http(method: "POST", uri: "/items")
          |operation Write { input: Put }
          |structure Put { item: Item }
          |structure Item { count: Integer }
          |""".stripMargin)
    val renderer                                   = new HttpServiceCodegenRenderer(model)
    val settings                                   = HttpServiceCodegenRendererSpec.internal.defaultFastApiSettings()
    def item(tag: String, strict: Boolean): String =
      renderer
        .render(settings.copy(tagFilter = Set(tag), validation = RequestValidationSettings(strict = strict)))
        .fold(errors => fail(errors.toString), _.find(_.relativePath.endsWith("/item.py")).get.content)

    val read = item("read", strict = true)
    assert(read.contains("_SmithplatesRequest"))
    assert(!item("write", strict = false).contains("_SmithplatesRequest"))
    assertEquals(item("write", strict = true), read)
  }

  test("HttpServiceCodegenRenderer emits configured HTTP server artifacts") {
    val model = HttpTestModelLoader.assemble(
      "example.smithy" ->
        """$version: "2.0"
          |namespace example
          |
          |use smithplates.codegen.http#httpService
          |use smithy.api#http
          |use smithy.api#tags
          |
          |@httpService
          |service WidgetApi {
          |    version: "1"
          |    operations: [GetWidget]
          |}
          |
          |@tags(["v1_widgets"])
          |@http(method: "GET", uri: "/v1/widgets/{id}", code: 200)
          |operation GetWidget {
          |    input: GetWidgetInput
          |    output: WidgetOutput
          |}
          |
          |structure GetWidgetInput {
          |    @required
          |    @httpLabel
          |    id: String
          |}
          |
          |structure WidgetOutput {
          |    @required
          |    id: String
          |}
          |""".stripMargin
    )

    val settings =
      HttpServiceCodegenSettings(
        templateDirectory = HttpServiceCodegenRendererSpec.internal.PythonServerTemplateDirectory,
        defaultFrameworkKey = "fastapi",
        enabledFrameworkKeys = List("fastapi"),
        sourceOutputDirectory = Some("src/generated"),
        testOutputDirectory = Some("tests"),
        artifacts = HttpServiceCodegenApiArtifacts.forEnabledFrameworks(
          serverTemplateDirectory = HttpServiceCodegenRendererSpec.internal.PythonServerTemplateDirectory,
          modelsTemplateDirectory = HttpServiceCodegenRendererSpec.internal.PythonModelsTemplateDirectory,
          frameworkKeys = List("fastapi"),
          emitModels = true
        ),
        rootNamespace = HttpServiceCodegenRendererSpec.internal.RootNamespace,
        packageNameOverride = None,
        modelsPackageNameOverride = None,
        emitModels = true,
        modelTemplateDirectory = Some(HttpServiceCodegenRendererSpec.internal.PythonModelsTemplateDirectory)
      )

    HttpServiceCodegenRenderer.render(model, settings) match {
      case Validated.Valid(artifacts) =>
        val paths = artifacts.map(_.relativePath).toSet
        assert(paths.contains("src/generated/example/widget_api/app_factory.py"))
        assert(paths.contains("src/generated/example/widget_api/apis/v1_widgets_api.py"))
        assert(paths.contains("src/generated/example/widget_api/apis/v1_widgets_api_base.py"))
        assert(paths.contains("src/generated/example/widget_output.py"))
      case Validated.Invalid(errors)  =>
        fail(errors.map(_.message).toList.mkString("; "))
    }
  }

  test("HttpServiceCodegenRenderer emits configured HTTP client artifacts") {
    val model = HttpTestModelLoader.assemble(
      "example.smithy" ->
        """$version: "2.0"
          |namespace example
          |
          |use smithplates.codegen.http#httpService
          |use smithy.api#http
          |use smithy.api#tags
          |
          |@httpService
          |service WidgetApi {
          |    version: "1"
          |    operations: [GetWidget]
          |}
          |
          |@tags(["v1_widgets"])
          |@http(method: "GET", uri: "/v1/widgets/{id}", code: 200)
          |operation GetWidget {
          |    input: GetWidgetInput
          |    output: WidgetOutput
          |}
          |
          |structure GetWidgetInput {
          |    @required
          |    @httpLabel
          |    id: String
          |}
          |
          |structure WidgetOutput {
          |    @required
          |    id: String
          |}
          |""".stripMargin
    )

    val settings =
      HttpServiceCodegenSettings(
        templateDirectory = HttpServiceCodegenRendererSpec.internal.PythonClientTemplateDirectory,
        defaultFrameworkKey = "httpx",
        enabledFrameworkKeys = List("httpx"),
        sourceOutputDirectory = Some("src/generated"),
        testOutputDirectory = Some("tests"),
        artifacts = HttpClientCodegenApiArtifacts.forEnabledLibraries(
          HttpServiceCodegenRendererSpec.internal.PythonClientTemplateDirectory,
          List("httpx")
        ) ++
          HttpServiceCodegenApiArtifacts.sharedModels(
            HttpServiceCodegenRendererSpec.internal.PythonModelsTemplateDirectory
          ),
        rootNamespace = HttpServiceCodegenRendererSpec.internal.RootNamespace,
        packageNameOverride = None,
        modelsPackageNameOverride = None,
        emitModels = true,
        modelTemplateDirectory = Some(HttpServiceCodegenRendererSpec.internal.PythonModelsTemplateDirectory)
      )

    HttpServiceCodegenRenderer.render(model, settings) match {
      case Validated.Valid(artifacts) =>
        val paths = artifacts.map(_.relativePath).toSet
        assert(paths.contains("src/generated/example/widget_api/client/client_registry.py"))
        assert(paths.contains("src/generated/example/widget_api/client/__init__.py"))
        assert(paths.contains("src/generated/example/widget_api/client/v1_widgets_client.py"))
        assert(!paths.exists(_.contains("/clients/")))
        assert(paths.contains("src/generated/example/widget_output.py"))
      case Validated.Invalid(errors)  =>
        fail(errors.map(_.message).toList.mkString("; "))
    }
  }

  test("HttpServiceCodegenRenderer includes None in protocol return type for Unit success responses") {
    val model = HttpTestModelLoader.assemble(
      "example.smithy" ->
        """$version: "2.0"
          |namespace example
          |
          |use smithplates.codegen.http#httpService
          |use smithy.api#error
          |use smithy.api#http
          |use smithy.api#httpError
          |use smithy.api#tags
          |
          |@httpService
          |service WidgetApi {
          |    version: "1"
          |    operations: [DeleteWidget]
          |}
          |
          |@tags(["v1_widgets"])
          |@http(method: "DELETE", uri: "/v1/widgets/{id}", code: 204)
          |operation DeleteWidget {
          |    input: DeleteWidgetInput
          |    output: Unit
          |    errors: [DeleteWidget404]
          |}
          |
          |structure DeleteWidgetInput {
          |    @required
          |    @httpLabel
          |    id: String
          |}
          |
          |@error("client")
          |@httpError(404)
          |structure DeleteWidget404 {
          |    @required
          |    message: String
          |}
          |""".stripMargin
    )

    val protocolContent =
      HttpServiceCodegenRendererSpec.internal.renderFastApiProtocolBase(model, "v1_widgets")

    assert(clue(protocolContent).contains(") -> DeleteWidget404 | None:"))
  }

  test("HttpServiceCodegenRenderer deduplicates protocol return types for shared @httpProblem error shapes") {
    val model = HttpTestModelLoader.assemble(
      "example.smithy" ->
        """$version: "2.0"
          |namespace example
          |
          |use smithplates.codegen.http#httpService
          |use smithplates.codegen.http#httpProblem
          |use smithy.api#error
          |use smithy.api#http
          |use smithy.api#httpPayload
          |use smithy.api#tags
          |
          |@httpService
          |service WidgetApi {
          |    version: "1"
          |    operations: [MutateWidget]
          |}
          |
          |@tags(["v1_widgets"])
          |@http(method: "PATCH", uri: "/v1/widgets/{id}", code: 200)
          |operation MutateWidget {
          |    input: MutateWidgetInput
          |    output: WidgetOutput
          |    errors: [MutateWidget404, MutateWidget409, MutateWidget422]
          |}
          |
          |structure MutateWidgetInput {
          |    @required
          |    @httpLabel
          |    id: String
          |
          |    @httpPayload
          |    @required
          |    body: WidgetPatch
          |}
          |
          |structure WidgetPatch {
          |    @required
          |    status: String
          |}
          |
          |structure WidgetOutput {
          |    @required
          |    id: String
          |}
          |
          |@httpProblem(
          |    type: "https://example.com/errors/widget-not-found"
          |    title: "Widget not found"
          |    code: 404
          |)
          |@error("client")
          |structure MutateWidget404 {
          |}
          |
          |@httpProblem(
          |    type: "https://example.com/errors/widget-conflict"
          |    title: "Widget conflict"
          |    code: 409
          |)
          |@error("client")
          |structure MutateWidget409 {
          |}
          |
          |@httpProblem(
          |    type: "https://example.com/errors/widget-invalid"
          |    title: "Widget invalid"
          |    code: 422
          |)
          |@error("client")
          |structure MutateWidget422 {
          |}
          |""".stripMargin
    )

    val protocolContent =
      HttpServiceCodegenRendererSpec.internal.renderFastApiProtocolBase(model, "v1_widgets")

    assert(
      clue(protocolContent).contains(
        ") -> WidgetOutput | MutateWidget404 | MutateWidget409 | MutateWidget422:"
      )
    )
    assert(!protocolContent.contains("Problem | Problem"))

    val artifacts       = HttpServiceCodegenRendererSpec.internal.renderFastApiArtifacts(model)
    val mutateWidget404 =
      artifacts.find(_.relativePath.endsWith("mutate_widget404.py")).map(_.content).getOrElse("")
    assert(mutateWidget404.contains("class MutateWidget404(HttpProblem)"))
    assert(
      mutateWidget404.contains(
        "from generated.smithplates.codegen.http.http_problem import HttpProblem"
      )
    )
    assert(mutateWidget404.contains("title: str | None = Field(default=\"Widget not found\")"))
  }

  test("HttpServiceCodegenRenderer imports enum types used in route parameter signatures") {
    val model = HttpTestModelLoader.assemble(
      "example.smithy" ->
        """$version: "2.0"
          |namespace example
          |
          |use smithplates.codegen.http#httpService
          |use smithy.api#http
          |use smithy.api#tags
          |use smithy.api#readonly
          |
          |@httpService
          |service WidgetApi {
          |    version: "1"
          |    operations: [SearchWidgets]
          |}
          |
          |enum WidgetStatus {
          |    ACTIVE
          |    ARCHIVED
          |}
          |
          |@tags(["v1_widgets"])
          |@http(method: "GET", uri: "/v1/widgets", code: 200)
          |@readonly
          |operation SearchWidgets {
          |    input: SearchWidgetsInput
          |    output: WidgetListOutput
          |}
          |
          |structure SearchWidgetsInput {
          |    @httpQuery("status")
          |    status: WidgetStatus
          |}
          |
          |structure WidgetListOutput {
          |    @required
          |    items: String
          |}
          |""".stripMargin
    )

    val protocolContent =
      HttpServiceCodegenRendererSpec.internal.renderFastApiProtocolBase(model, "v1_widgets")

    assert(protocolContent.contains("from generated.example.widget_status import WidgetStatus"))
    assert(protocolContent.contains("status: WidgetStatus | None"))

    val artifacts    = HttpServiceCodegenRendererSpec.internal.renderFastApiArtifacts(model)
    val enumArtifact =
      artifacts.find(_.relativePath.endsWith("widget_status.py")).map(_.content).getOrElse("")
    assert(enumArtifact.contains("class WidgetStatus(StrEnum)"))
    assert(enumArtifact.contains("ACTIVE = \"ACTIVE\""))
  }

  test("HttpServiceCodegenRenderer filters services by serviceFilter") {
    val model = HttpTestModelLoader.assemble(
      "example.smithy" ->
        """$version: "2.0"
          |namespace example
          |
          |use smithplates.codegen.http#httpService
          |use smithy.api#http
          |use smithy.api#tags
          |
          |@httpService
          |service AlphaApi {
          |    version: "1"
          |    operations: [GetAlpha]
          |}
          |
          |@httpService
          |service BetaApi {
          |    version: "1"
          |    operations: [GetBeta]
          |}
          |
          |@tags(["alpha"])
          |@http(method: "GET", uri: "/alpha/{id}", code: 200)
          |operation GetAlpha {
          |    input: GetAlphaInput
          |    output: AlphaOutput
          |}
          |
          |@tags(["beta"])
          |@http(method: "GET", uri: "/beta/{id}", code: 200)
          |operation GetBeta {
          |    input: GetBetaInput
          |    output: BetaOutput
          |}
          |
          |structure GetAlphaInput {
          |    @required
          |    @httpLabel
          |    id: String
          |}
          |
          |structure AlphaOutput {
          |    @required
          |    id: String
          |}
          |
          |structure GetBetaInput {
          |    @required
          |    @httpLabel
          |    id: String
          |}
          |
          |structure BetaOutput {
          |    @required
          |    id: String
          |}
          |""".stripMargin
    )

    val allSettings =
      HttpServiceCodegenRendererSpec.internal.defaultFastApiSettings()
    HttpServiceCodegenRenderer.render(model, allSettings) match {
      case Validated.Valid(allArtifacts) =>
        val allPaths = allArtifacts.map(_.relativePath).toSet
        assert(allPaths.exists(_.contains("alpha")), s"expected alpha artifacts without filter")
        assert(allPaths.exists(_.contains("beta")), s"expected beta artifacts without filter")
      case Validated.Invalid(errors)     =>
        fail(errors.map(_.message).toList.mkString("; "))
    }

    val filteredSettings =
      HttpServiceCodegenRendererSpec.internal.defaultFastApiSettings(
        serviceFilter = Some(Set("AlphaApi"))
      )
    HttpServiceCodegenRenderer.render(model, filteredSettings) match {
      case Validated.Valid(filteredArtifacts) =>
        val filteredPaths = filteredArtifacts.map(_.relativePath).toSet
        assert(filteredPaths.exists(_.contains("alpha")), s"expected alpha artifacts with filter")
        assert(!filteredPaths.exists(_.contains("beta")), s"expected no beta artifacts with filter")
      case Validated.Invalid(errors)          =>
        fail(errors.map(_.message).toList.mkString("; "))
    }
  }

  test("HttpServiceCodegenRenderer matches services by full shape ID") {
    val model = HttpTestModelLoader.assemble(
      "example.smithy" ->
        """$version: "2.0"
          |namespace example
          |
          |use smithplates.codegen.http#httpService
          |use smithy.api#http
          |use smithy.api#tags
          |
          |@httpService
          |service AlphaApi {
          |    version: "1"
          |    operations: [GetAlpha]
          |}
          |
          |@httpService
          |service BetaApi {
          |    version: "1"
          |    operations: [GetBeta]
          |}
          |
          |@tags(["alpha"])
          |@http(method: "GET", uri: "/alpha/{id}", code: 200)
          |operation GetAlpha {
          |    input: GetAlphaInput
          |    output: AlphaOutput
          |}
          |
          |@tags(["beta"])
          |@http(method: "GET", uri: "/beta/{id}", code: 200)
          |operation GetBeta {
          |    input: GetBetaInput
          |    output: BetaOutput
          |}
          |
          |structure GetAlphaInput {
          |    @required
          |    @httpLabel
          |    id: String
          |}
          |
          |structure AlphaOutput {
          |    @required
          |    id: String
          |}
          |
          |structure GetBetaInput {
          |    @required
          |    @httpLabel
          |    id: String
          |}
          |
          |structure BetaOutput {
          |    @required
          |    id: String
          |}
          |""".stripMargin
    )

    val fullShapeIdSettings =
      HttpServiceCodegenRendererSpec.internal.defaultFastApiSettings(
        serviceFilter = Some(Set("example#AlphaApi"))
      )
    HttpServiceCodegenRenderer.render(model, fullShapeIdSettings) match {
      case Validated.Valid(filteredArtifacts) =>
        val filteredPaths = filteredArtifacts.map(_.relativePath).toSet
        assert(filteredPaths.exists(_.contains("alpha")), s"expected alpha artifacts with full shape ID filter")
        assert(!filteredPaths.exists(_.contains("beta")), s"expected no beta artifacts with full shape ID filter")
      case Validated.Invalid(errors)          =>
        fail(errors.map(_.message).toList.mkString("; "))
    }
  }

  test("HttpServiceCodegenRenderer renders FastAPI REST authentication") {
    val model                         = HttpTestModelLoader.assemble(
      "auth.smithy" ->
        """$version: "2.0"
          |namespace example
          |
          |use smithplates.codegen.http#httpCookieAuth
          |use smithplates.codegen.http#httpService
          |use smithy.api#auth
          |use smithy.api#http
          |use smithy.api#httpApiKeyAuth
          |use smithy.api#httpBearerAuth
          |use smithy.api#optionalAuth
          |use smithy.api#tags
          |
          |@httpService
          |@httpBearerAuth
          |@httpApiKeyAuth(name: "X-API-Key", in: "header", scheme: "ApiKey")
          |@httpCookieAuth(name: "session")
          |@auth([httpBearerAuth, httpApiKeyAuth, httpCookieAuth])
          |service WidgetApi {
          |    version: "1"
          |    operations: [Required, Optional, Public]
          |}
          |
          |@tags(["v1_widgets"])
          |@http(method: "GET", uri: "/required", code: 204)
          |operation Required {}
          |
          |@optionalAuth
          |@tags(["v1_widgets"])
          |@http(method: "GET", uri: "/optional", code: 204)
          |operation Optional {}
          |
          |@auth([])
          |@tags(["v1_widgets"])
          |@http(method: "GET", uri: "/public", code: 204)
          |operation Public {}
          |""".stripMargin
    )
    val artifacts                     = HttpServiceCodegenRendererSpec.internal.renderFastApiArtifacts(model)
    def content(path: String): String =
      artifacts.find(_.relativePath.endsWith(path)).map(_.content).getOrElse(fail(s"missing generated $path"))

    val services = content("/server_auth.py")
    val factory  = content("/app_factory.py")
    val bindings = content("/operation_bindings.py")
    val protocol = content("/apis/v1_widgets_api_base.py")
    val routes   = content("/apis/v1_widgets_api.py")

    assert(clue(services).contains("class AuthCredential:"))
    assert(clue(services).contains("class AuthContext:"))
    assert(clue(services).contains("class AuthVerifier(Protocol):"))
    assert(clue(factory).contains("auth_verifier: AuthVerifier"))
    assert(clue(factory).contains("app.state.auth_verifier = auth_verifier"))
    assert(clue(bindings).contains("location=\"header\""))
    assert(clue(bindings).contains("prefix=\"ApiKey\""))
    assert(clue(bindings).contains("\"smithy.api#httpBearerAuth\","))
    assert(clue(bindings).contains("allows_anonymous=True"))
    assert(clue(protocol).contains("auth: AuthContext,"))
    assert(clue(protocol).contains("auth: AuthContext | None,"))
    assert(clue(routes).contains("authenticate_required_request("))
    assert(clue(routes).contains("authenticate_optional_request("))
    assert(!clue(routes).contains("async def public(\n    services:" + "\n    request: Request,"))
  }

  test("HttpServiceCodegenRenderer renders Python and TypeScript REST client authentication") {
    val model = HttpTestModelLoader.assemble("auth.smithy" -> HttpServiceCodegenRendererSpec.internal.authModel)

    val python                                                              = HttpServiceCodegenRendererSpec.internal.renderClientArtifacts(model, "python", "httpx2")
    val typescript                                                          = HttpServiceCodegenRendererSpec.internal.renderClientArtifacts(model, "typescript", "fetch")
    def content(artifacts: List[HttpCodegenArtifact], path: String): String =
      artifacts.find(_.relativePath.endsWith(path)).map(_.content).getOrElse(fail(s"missing generated $path"))

    val pythonBindings = content(python, "/client/operation_bindings.py")
    val pythonClient   = content(python, "/client/auth_client.py")
    val pythonRegistry = content(python, "/client/client_registry.py")
    assert(clue(content(python, "/client_auth.py")).contains("class AuthProvider(Protocol):"))
    assert(clue(pythonBindings).contains("def apply_operation_auth("))
    assert(clue(pythonBindings).contains("location=\"cookie\""))
    assert(clue(pythonClient).contains("auth_provider: AuthProvider | None = None"))
    assert(clue(pythonClient).contains("apply_operation_auth("))
    assert(clue(pythonRegistry).contains("auth_provider: AuthProvider | None = None"))

    val typescriptBindings = content(typescript, "/client/operationBindings.ts")
    val typescriptClient   = content(typescript, "/clients/authClient.ts")
    val typescriptRegistry = content(typescript, "/client/clientRegistry.ts")
    assert(clue(typescriptBindings).contains("export interface AuthProvider"))
    assert(clue(typescriptBindings).contains("export function applyOperationAuth("))
    assert(clue(typescriptClient).contains("authProvider?: AuthProvider"))
    assert(clue(typescriptClient).contains("credentials: \"include\""))
    assert(clue(typescriptRegistry).contains("authProvider?: AuthProvider"))
  }

  test("Python authenticated clients import query encoding for header-only auth") {
    val model   = HttpTestModelLoader.assemble(
      "bearer-auth.smithy" ->
        """$version: "2.0"
          |namespace example
          |
          |use smithplates.codegen.http#httpService
          |use smithy.api#auth
          |use smithy.api#http
          |use smithy.api#httpBearerAuth
          |use smithy.api#tags
          |
          |@httpService
          |@httpBearerAuth
          |@auth([httpBearerAuth])
          |service BearerApi {
          |    version: "1"
          |    operations: [Secured]
          |}
          |
          |@tags(["bearer"])
          |@http(method: "POST", uri: "/secured", code: 204)
          |operation Secured {}
          |""".stripMargin
    )
    val python  = HttpServiceCodegenRendererSpec.internal.renderClientArtifacts(model, "python", "httpx2")
    val clients = python.filter(_.relativePath.contains("/client/bearer_"))

    assertEquals(clients.size, 1)
    clients.foreach { client =>
      assert(clue(client.content).contains("from urllib.parse import quote"))
      assert(clue(client.content).contains("from urllib.parse import urlencode"))
      assert(clue(client.content).contains("query_string = urlencode(query_params, quote_via=quote)"))
    }
  }

  val signedUpload = """$version: "2"
      |namespace example
      |use smithplates.codegen.http#httpService
      |use smithplates.codegen.http#signedBy
      |@httpService service Files { version: "1", operations: [Upload] }
      |@tags(["files"]) @http(method: "POST", uri: "/files", code: 200)
      |operation Upload {
      |    input := {
      |        @required @httpQuery("sig") signature: String
      |        @required @httpPayload @signedBy("signature") data: Blob
      |    }
      |}
      |""".stripMargin

  def assertPayloadRejected(source: String, reason: String): Unit = {
    import HttpServiceCodegenRendererSpec.internal.*
    val renderer = new HttpServiceCodegenRenderer(HttpTestModelLoader.assemble("upload.smithy" -> source))
    val clients  = List("httpx", "httpx2").map(lib => clientSettings("python", lib, s"$lib.sync"))
    (defaultFastApiSettings() :: clients).foreach { settings =>
      val errors = renderer.render(settings).fold(_.toList, _ => fail(s"${settings.defaultFrameworkKey}: $source"))
      assert(errors.exists(_.message.contains(reason)), errors.toString)
    }
  }

  test("Python rejects ambiguous flattened input names before rendering routes or clients") {
    val source = signedUpload
      .replace("""@httpQuery("sig")""", """@httpHeader("X-Proof")""")
      .replace("signature", "proofValue")
      .replace("data: Blob", "proof_value: Blob")
    val reason = "ambiguous Python parameter 'proof_value' on 'Upload' for members proofValue, proof_value"
    assertPayloadRejected(source, reason)
    assertPayloadRejected(source.replace("""@signedBy("proofValue")""", ""), reason)
  }

  test("signed payloads reject non-null defaults without a shared Python representation") {
    for ((target, value, definition) <- List(
                                          ("Timestamp", "0", ""),
                                          ("Instant", "0", "@default(0) timestamp Instant"),
                                          ("Document", "{}", ""),
                                          ("Document", "[]", ""),
                                          ("Bytes", "\"\"", "blob Bytes")
                                        )) {
      val source = signedUpload.replace("data: Blob", s"@default($value) data: $target") + definition
      assertPayloadRejected(source, "Unsupported @default on @signedBy payload 'data'")
    }
  }

  test("a null override clears the signed timestamp alias default") {
    import HttpServiceCodegenRendererSpec.internal.*
    val source       = signedUpload.replace("data: Blob", "@default(null) data: Instant") + "@default(0) timestamp Instant"
    val model        = HttpTestModelLoader.assemble("upload.smithy" -> source)
    val files        = HttpServiceCodegenRenderer.render(model, defaultFastApiSettings()).fold(e => fail(e.toString), identity)
    val requiredBody = """"requestBody":\s*\{\s*"required": True""".r
    assert(files.exists(file => requiredBody.findFirstIn(file.content).isDefined))
  }

  test("signed and binary operations reject URI query literals before rendering routes or clients") {
    val plain    = signedUpload.replace("""@signedBy("signature")""", "")
    val download = plain
      .replace("input := {", "input := {}\n    output := {")
      .replace("""@required @httpQuery("sig") signature: String""", "")
    List(
      signedUpload.replace("Blob", "String") -> "?version=1",
      signedUpload                           -> "?flag",
      plain                                  -> "?a=1&b=2",
      download                               -> "?version=1"
    ).foreach { case (source, query) =>
      assertPayloadRejected(source.replace("/files", s"/files$query"), "URI query literals")
    }
  }

  test("signed and binary requests reserve media and framing headers even for optional bodies") {
    val signed   = signedUpload.replace("""@httpQuery("sig")""", """@httpHeader("X-Signature")""")
    val optional = signed.replace("""@required @httpPayload @signedBy("signature")""", "@httpPayload")
    List(
      signed.replace("Blob", "String") -> "Content-Type",
      signed                           -> "cOnTeNt-TyPe",
      optional                         -> "content-type",
      optional                         -> "Content-Length",
      signed                           -> "Transfer-Encoding"
    ).foreach { case (source, header) =>
      val input = source.replace("input := {", s"""input := { @required @httpHeader("$header") media: String""")
      assertPayloadRejected(input, "transport-controlled")
    }
  }

  test("only active header auth reserves payload headers") {
    import HttpServiceCodegenRendererSpec.internal.*
    def source(name: String, location: String) = signedUpload.replace(
      "@httpService",
      s"""@httpApiKeyAuth(name: "$name", in: "$location") @auth([httpApiKeyAuth]) @httpService"""
    )
    for (header <- List("cOnTeNt-TyPe", "Content-Length", "Transfer-Encoding"))
      assertPayloadRejected(source(header, "header"), "transport-controlled")
    val optional                               =
      source("Content-Type", "header").replace("""@required @httpPayload @signedBy("signature")""", "@httpPayload")
    assertPayloadRejected(optional, "transport-controlled")
    assertPayloadRejected(source("sig", "query"), "authentication conflicts")
    for (valid <- List(source("Content-Type", "query"), optional.replace("@tags", "@auth([]) @tags"))) {
      val model = HttpTestModelLoader.assemble("upload.smithy" -> valid)
      assert(HttpServiceCodegenRenderer.render(model, clientSettings("python", "httpx")).isValid)
    }
  }

  test("signed document aliases exclude null at the OpenAPI request root") {
    import HttpServiceCodegenRendererSpec.internal.*
    val source = signedUpload.replace("data: Blob", "data: Content") + "document Content"
    val model  = HttpTestModelLoader.assemble("upload.smithy" -> source)
    val files  = HttpServiceCodegenRenderer.render(model, defaultFastApiSettings()).fold(e => fail(e.toString), identity)
    assert(files.exists(_.content.contains(""""not": {"type": "null"}""")))
  }

  test("only tracing clients reserve trace context headers for propagation") {
    import HttpServiceCodegenRendererSpec.internal.*
    val upload                                   = signedUpload.replace("""@signedBy("signature")""", "")
    val download                                 = upload.replace("@required @httpPayload", "}\n    output := { @required @httpPayload")
    def apiKey(source: String, location: String) = source.replace(
      "@httpService",
      s"""@httpApiKeyAuth(name: "TraceState", in: "$location") @auth([httpApiKeyAuth]) @httpService"""
    )
    def renderer(source: String)                 =
      new HttpServiceCodegenRenderer(HttpTestModelLoader.assemble("upload.smithy" -> source))
    for (library <- List("httpx", "httpx2")) {
      val settings  = clientSettings("python", library)
      val traced    = settings.copy(openTelemetry = settings.openTelemetry.copy(traces = true))
      val metrics   = settings.copy(openTelemetry = settings.openTelemetry.copy(metrics = true))
      val proofs    = List("TraceParent", "tRaCeState").map(header =>
        signedUpload.replace("""@httpQuery("sig")""", s"""@httpHeader("$header")"""))
      val conflicts = List(signedUpload.replace("Blob", "String"), upload, download).flatMap { source =>
        List(
          apiKey(source, "header"),
          source.replace("input := {", """input := { @httpHeader("TRACEPARENT") context: String"""))
      }
      for (source <- proofs ++ conflicts) {
        val client = renderer(source)
        assert(client.render(traced).fold(_.exists(_.message.contains("client tracing")), _ => false))
        assert(client.render(metrics).isValid)
      }
      val query     = signedUpload.replace("\"sig\"", "\"traceparent\"")
      val inactive  = apiKey(signedUpload, "header").replace("@tags", "@auth([]) @tags")
      for (source <- List(query, inactive, apiKey(signedUpload, "query")))
        assert(renderer(source).render(traced).isValid)
    }
  }

  test("unsupported clients cannot silently send signed or binary requests as JSON") {
    import HttpServiceCodegenRendererSpec.internal.*
    val source   = signedUpload
    val model    = HttpTestModelLoader.assemble("upload.smithy" -> source)
    val renderer = new HttpServiceCodegenRenderer(model)
    val client   = clientSettings("python", "httpx")
    val custom   = client.copy(templateDirectory = "classpath:python/custom-http-templates")
    for (settings <- List(custom, clientSettings("typescript", "fetch"))) {
      val errors = renderer.render(settings).fold(_.toList, _ => fail("missing signature support"))
      assert(errors.exists(_.message.contains("@signedBy")))
    }
    val plain    = HttpTestModelLoader.assemble("upload.smithy" -> source.replace("""@signedBy("signature")""", ""))
    val result   = HttpServiceCodegenRenderer.render(plain, clientSettings("typescript", "axios"))
    assert(result.fold(_.exists(_.message.contains("blob HTTP payload")), _ => false))
  }

  test("HttpServiceCodegenRenderer rejects unsupported authenticated targets") {
    val authModel     = HttpTestModelLoader.assemble("auth.smithy" -> HttpServiceCodegenRendererSpec.internal.authModel)
    val axiosSettings = HttpServiceCodegenRendererSpec.internal.clientSettings("typescript", "axios")
    HttpServiceCodegenRenderer.render(authModel, axiosSettings) match {
      case Validated.Valid(_)        => fail("expected authenticated axios generation to fail")
      case Validated.Invalid(errors) =>
        assert(errors.exists(_.message.contains("not supported by HTTP target 'axios'")))
    }

    val customSettings = HttpServiceCodegenRendererSpec.internal
      .clientSettings("typescript", "fetch")
      .copy(templateDirectory = "classpath:typescript/custom-http-templates")
    HttpServiceCodegenRenderer.render(authModel, customSettings) match {
      case Validated.Valid(_)        => fail("expected custom authenticated target generation to fail")
      case Validated.Invalid(errors) =>
        assert(errors.exists(_.message.contains("not supported by HTTP target 'fetch'")))
    }

    val websocketModel = HttpTestModelLoader.assemble(
      "websocket-auth.smithy" -> HttpServiceCodegenRendererSpec.internal.authenticatedWebsocketModel
    )
    val fetchSettings  = HttpServiceCodegenRendererSpec.internal.clientSettings("typescript", "fetch")
    HttpServiceCodegenRenderer.render(websocketModel, fetchSettings) match {
      case Validated.Valid(_)        => fail("expected authenticated WebSocket generation to fail")
      case Validated.Invalid(errors) =>
        assert(errors.exists(_.message.contains("authenticated WebSocket operation 'Stream' is not supported")))
    }

    val publicWebsocket = HttpTestModelLoader.assemble(
      "public-websocket.smithy" -> HttpServiceCodegenRendererSpec.internal.authenticatedWebsocketModel
        .replace("@websocket\n", "@auth([])\n@websocket\n")
    )
    assert(HttpServiceCodegenRenderer.render(publicWebsocket, fetchSettings).isValid)
  }

  test("Python client and server allow shared public REST and WebSocket aliases alongside bearer auth") {
    val source = HttpServiceCodegenRendererSpec.internal.authenticatedWebsocketModel
      .replace("operation Stream {", "operation StreamEvents {")
      .replace("[Stream]", "[StreamEvents, stream_events, Lookup]")
      .replace("@websocket\n", "@auth([])\n@websocket\n") +
      """
        |@auth([])
        |@tags(["stream"])
        |@http(method: "GET", uri: "/events", code: 200)
        |operation stream_events {}
        |
        |@tags(["stream"])
        |@http(method: "GET", uri: "/lookup", code: 200)
        |operation Lookup {}
        |""".stripMargin
    val model  = HttpTestModelLoader.assemble("shared.smithy" -> source)
    List(
      HttpServiceCodegenRendererSpec.internal.defaultFastApiSettings(),
      HttpServiceCodegenRendererSpec.internal.clientSettings("python", "httpx")
    ).foreach { settings =>
      assert(HttpServiceCodegenRenderer.render(model, settings).isValid)
    }
  }

  test("Python client and server reject conflicting REST and WebSocket auth keys") {
    val source = HttpServiceCodegenRendererSpec.internal.authenticatedWebsocketModel
      .replace("operation Stream {", "operation stream_events {")
      .replace("[Stream]", "[StreamEvents, stream_events]") +
      """
        |@optionalAuth
        |@tags(["stream"])
        |@http(method: "GET", uri: "/events", code: 200)
        |operation StreamEvents {}
        |""".stripMargin
    val model  = HttpTestModelLoader.assemble("ambiguous.smithy" -> source)
    List(
      HttpServiceCodegenRendererSpec.internal.defaultFastApiSettings(),
      HttpServiceCodegenRendererSpec.internal.clientSettings("python", "httpx")
    ).foreach { settings =>
      HttpServiceCodegenRenderer.render(model, settings) match {
        case Validated.Valid(_)        => fail("expected ambiguous auth keys to fail generation")
        case Validated.Invalid(errors) =>
          assert(errors.exists(_.message.contains("ambiguous Python auth binding 'stream_events'")))
      }
    }
  }

  test("Python WebSocket clients accept bearer auth but never discard unsupported alternatives") {
    val source = HttpServiceCodegenRendererSpec.internal.authenticatedWebsocketModel
    val bearer = HttpTestModelLoader.assemble("bearer.smithy" -> source)
    val mixed  = HttpTestModelLoader.assemble(
      "mixed.smithy" -> source.replace(
        "@auth([httpBearerAuth])",
        """@httpApiKeyAuth(name: "X-Key", in: "header")
          |@auth([httpBearerAuth, httpApiKeyAuth])""".stripMargin
      )
    )
    List("httpx", "httpx2").foreach { library =>
      val settings = HttpServiceCodegenRendererSpec.internal.clientSettings("python", library)
      assert(HttpServiceCodegenRenderer.render(bearer, settings).isValid)
      assert(HttpServiceCodegenRenderer.render(mixed, settings).isInvalid)
    }
  }
}
object HttpServiceCodegenRendererSpec {

  /** Internal implementation surface — not part of the stable API; subject to change without notice. */
  object internal {
    val PythonServerTemplateDirectory     = "classpath:python/src/http/server"
    val PythonClientTemplateDirectory     = "classpath:python/src/http/client"
    val PythonModelsTemplateDirectory     = "classpath:python/src/http/models"
    val TypeScriptClientTemplateDirectory = "classpath:typescript/src/http/client"
    val TypeScriptModelsTemplateDirectory = "classpath:typescript/src/http/models"
    val RootNamespace                     = Some("generated")

    val authModel: String =
      """$version: "2.0"
        |namespace example
        |
        |use smithplates.codegen.http#httpCookieAuth
        |use smithplates.codegen.http#httpService
        |use smithy.api#auth
        |use smithy.api#http
        |use smithy.api#httpApiKeyAuth
        |use smithy.api#httpBearerAuth
        |use smithy.api#optionalAuth
        |use smithy.api#tags
        |
        |@httpService
        |@httpBearerAuth
        |@httpApiKeyAuth(name: "api_key", in: "query")
        |@httpCookieAuth(name: "session")
        |@auth([httpBearerAuth, httpApiKeyAuth, httpCookieAuth])
        |service AuthApi {
        |    version: "1"
        |    operations: [Required, Optional, Public]
        |}
        |
        |@tags(["auth"])
        |@http(method: "GET", uri: "/required", code: 204)
        |operation Required {}
        |
        |@optionalAuth
        |@tags(["auth"])
        |@http(method: "GET", uri: "/optional", code: 204)
        |operation Optional {}
        |
        |@auth([])
        |@tags(["auth"])
        |@http(method: "GET", uri: "/public", code: 204)
        |operation Public {}
        |""".stripMargin

    val authenticatedWebsocketModel: String =
      """$version: "2.0"
        |namespace example
        |
        |use smithplates.codegen.http#httpService
        |use smithplates.codegen.http#websocket
        |use smithy.api#auth
        |use smithy.api#http
        |use smithy.api#httpBearerAuth
        |use smithy.api#tags
        |
        |@httpService
        |@httpBearerAuth
        |@auth([httpBearerAuth])
        |service StreamApi {
        |    version: "1"
        |    operations: [Stream]
        |}
        |
        |@websocket
        |@tags(["stream"])
        |@http(method: "GET", uri: "/stream", code: 200)
        |operation Stream {
        |    input: StreamMessage
        |    output: StreamMessage
        |}
        |
        |structure StreamMessage {
        |    value: String
        |}
        |""".stripMargin

    def clientSettings(language: String, library: String, extraVariants: String*): HttpServiceCodegenSettings = {
      val (clientDirectory, modelsDirectory) = language match {
        case "python"     => PythonClientTemplateDirectory     -> PythonModelsTemplateDirectory
        case "typescript" => TypeScriptClientTemplateDirectory -> TypeScriptModelsTemplateDirectory
        case other        => throw new IllegalArgumentException(s"unsupported test language $other")
      }
      HttpServiceCodegenSettings(
        templateDirectory = clientDirectory,
        defaultFrameworkKey = library,
        enabledFrameworkKeys = List(library),
        sourceOutputDirectory = Some("src/generated"),
        testOutputDirectory = Some("tests"),
        artifacts =
          HttpClientCodegenApiArtifacts.forEnabledLibraries(clientDirectory, library :: extraVariants.toList) ++
            HttpServiceCodegenApiArtifacts.sharedModels(modelsDirectory),
        rootNamespace = RootNamespace,
        packageNameOverride = None,
        modelsPackageNameOverride = None,
        emitModels = true,
        modelTemplateDirectory = Some(modelsDirectory)
      )
    }

    def renderClientArtifacts(
        model: software.amazon.smithy.model.Model,
        language: String,
        library: String
    ): List[HttpCodegenArtifact] =
      HttpServiceCodegenRenderer.render(model, clientSettings(language, library)) match {
        case Validated.Valid(artifacts) => artifacts
        case Validated.Invalid(errors)  =>
          throw new IllegalStateException(errors.map(_.message).toList.mkString("; "))
      }

    def renderFastApiProtocolBase(model: software.amazon.smithy.model.Model, routeGroupTag: String): String =
      renderFastApiArtifacts(model)
        .find(_.relativePath == s"src/generated/example/widget_api/apis/${routeGroupTag}_api_base.py")
        .map(_.content)
        .getOrElse(
          throw new IllegalStateException(
            s"Missing generated protocol artifact at src/generated/example/widget_api/apis/${routeGroupTag}_api_base.py"
          )
        )

    def renderFastApiArtifacts(
        model: software.amazon.smithy.model.Model
    ): List[HttpCodegenArtifact] = {
      val settings = defaultFastApiSettings()

      HttpServiceCodegenRenderer.render(model, settings) match {
        case Validated.Valid(artifacts) => artifacts
        case Validated.Invalid(errors)  =>
          throw new IllegalStateException(errors.map(_.message).toList.mkString("; "))
      }
    }

    def defaultFastApiSettings(
        serviceFilter: Option[Set[String]] = None
    ): HttpServiceCodegenSettings =
      HttpServiceCodegenSettings(
        templateDirectory = PythonServerTemplateDirectory,
        defaultFrameworkKey = "fastapi",
        enabledFrameworkKeys = List("fastapi"),
        sourceOutputDirectory = Some("src/generated"),
        testOutputDirectory = Some("tests"),
        artifacts = HttpServiceCodegenApiArtifacts.forEnabledFrameworks(
          serverTemplateDirectory = PythonServerTemplateDirectory,
          modelsTemplateDirectory = PythonModelsTemplateDirectory,
          frameworkKeys = List("fastapi"),
          emitModels = true
        ),
        rootNamespace = RootNamespace,
        packageNameOverride = None,
        modelsPackageNameOverride = None,
        emitModels = true,
        modelTemplateDirectory = Some(PythonModelsTemplateDirectory),
        serviceFilter = serviceFilter
      )
  }
}
