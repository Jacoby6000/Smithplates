package com.jacoby6000.smithplates.plugin

import cats.syntax.all.*
import com.jacoby6000.smithplates.codegen.core.planning.CodegenOutput
import com.jacoby6000.smithplates.codegen.core.planning.CodegenPlanner
import com.jacoby6000.smithplates.codegen.core.planning.OpenTelemetrySettings
import com.jacoby6000.smithplates.codegen.core.planning.OutputId
import com.jacoby6000.smithplates.codegen.core.planning.SmithyBinding
import com.jacoby6000.smithplates.codegen.core.planning.config.CodegenOutputDeckLoader
import com.jacoby6000.smithplates.http.service.renderer.HttpClientCodegenApiArtifacts
import com.jacoby6000.smithplates.http.service.renderer.HttpCodegenTemplatePaths
import com.jacoby6000.smithplates.http.service.renderer.HttpServiceCodegenApiArtifacts
import com.jacoby6000.smithplates.http.service.renderer.HttpServiceCodegenSettings
import com.jacoby6000.smithplates.http.service.renderer.RequestValidationSettings
import com.jacoby6000.smithplates.plugin.config.PluginConfigDecoders
import com.jacoby6000.smithplates.plugin.config.PluginConfigDecoding
import com.jacoby6000.smithplates.sql.SqlValidated
import com.jacoby6000.smithplates.sql.model.InvalidPluginConfig
import io.circe.Json

final case class HttpServerTarget(
    webFramework: Option[String],
    templateDirectory: Option[String],
    additionalTemplatesDirectory: Option[String] = None,
    packageName: Option[String],
    openTelemetry: OpenTelemetrySettings = OpenTelemetrySettings(),
    validation: RequestValidationSettings = RequestValidationSettings()
) {
  def toCodegenSettings(
      languageId: String,
      routeGroupTags: List[String],
      rootNamespace: Option[String],
      modelsPackageNameOverride: Option[String],
      emitModels: Boolean,
      sourceOutputDir: String,
      testOutputDir: String,
      serviceFilter: Option[Set[String]] = None
  ): SqlValidated[HttpServiceCodegenSettings] = {
    val _                       = routeGroupTags
    val serverTemplateDirectory =
      HttpLanguageTargetTemplateValidator.resolveServerTemplateDirectory(this, languageId)
    val modelsTemplateDirectory =
      HttpLanguageTargetTemplateValidator.defaultModelsTemplateDirectory(languageId)
    HttpLanguageTarget.internal
      .resolveFrameworkKey(languageId, "http.server.webFramework", serverTemplateDirectory, webFramework)
      .andThen { frameworkKey =>
        HttpLanguageTarget.internal
          .composedServerArtifacts(
            serverTemplateDirectory = serverTemplateDirectory,
            modelsTemplateDirectory = modelsTemplateDirectory,
            frameworkKeys = if (frameworkKey.isEmpty) Nil else List(frameworkKey),
            emitModels = emitModels,
            additionalTemplatesDirectory = additionalTemplatesDirectory
          )
          .andThen(ConsumerCodegenOutputs.withTelemetry(languageId, openTelemetry, List("http", "server")))
          .map { artifacts =>
            HttpLanguageTarget.buildCodegenSettings(
              validation = validation,
              frameworkKey = frameworkKey,
              openTelemetry = openTelemetry,
              templateDirectory = serverTemplateDirectory,
              rootNamespace = rootNamespace,
              packageNameOverride = packageName,
              modelsPackageNameOverride = modelsPackageNameOverride,
              emitModels = emitModels,
              sourceOutputDir = sourceOutputDir,
              testOutputDir = testOutputDir,
              artifacts = artifacts,
              modelTemplateDirectory = Some(modelsTemplateDirectory),
              serviceFilter = serviceFilter
            )
          }
      }
  }
}

final case class HttpClientTarget(
    httpLibrary: Option[String],
    templateDirectory: Option[String],
    additionalTemplatesDirectory: Option[String] = None,
    packageName: Option[String],
    mode: HttpClientMode = HttpClientMode.Default,
    openTelemetry: OpenTelemetrySettings = OpenTelemetrySettings()
) {
  def toCodegenSettings(
      languageId: String,
      routeGroupTags: List[String],
      rootNamespace: Option[String],
      modelsPackageNameOverride: Option[String],
      emitModels: Boolean,
      sourceOutputDir: String,
      testOutputDir: String,
      serviceFilter: Option[Set[String]] = None
  ): SqlValidated[HttpServiceCodegenSettings] = {
    val _                       = routeGroupTags
    val clientTemplateDirectory =
      HttpLanguageTargetTemplateValidator.resolveClientTemplateDirectory(this, languageId)
    val modelsTemplateDirectory =
      HttpLanguageTargetTemplateValidator.defaultModelsTemplateDirectory(languageId)
    HttpLanguageTarget.internal
      .resolveClientLibraryKey(languageId, clientTemplateDirectory, httpLibrary)
      .andThen { libraryKey =>
        val variantKeys = if (libraryKey.isEmpty) Nil else mode.variantKeys(libraryKey)
        HttpLanguageTarget.internal
          .composedClientArtifacts(
            clientTemplateDirectory = clientTemplateDirectory,
            modelsTemplateDirectory = modelsTemplateDirectory,
            libraryKeys = variantKeys,
            emitModels = emitModels,
            additionalTemplatesDirectory = additionalTemplatesDirectory
          )
          .andThen(ConsumerCodegenOutputs.withTelemetry(languageId, openTelemetry, List("http")))
          .map { artifacts =>
            HttpLanguageTarget.buildCodegenSettings(
              frameworkKey = libraryKey,
              openTelemetry = openTelemetry,
              templateDirectory = clientTemplateDirectory,
              rootNamespace = rootNamespace,
              packageNameOverride = packageName,
              modelsPackageNameOverride = modelsPackageNameOverride,
              emitModels = emitModels,
              sourceOutputDir = sourceOutputDir,
              testOutputDir = testOutputDir,
              artifacts = artifacts,
              modelTemplateDirectory = Some(modelsTemplateDirectory),
              serviceFilter = serviceFilter
            )
          }
      }
  }
}

enum HttpOutputTarget {
  case Client, Server, Models, Runtime
}

final case class HttpServiceOutputEntry(
    services: Option[List[String]],
    sourceOutputDir: String,
    testOutputDir: String,
    packageName: Option[String],
    targets: Set[HttpOutputTarget] = Set.empty,
    namespaces: Set[String] = Set.empty,
    tags: Set[String] = Set.empty
) {
  import HttpOutputTarget.*

  def select(
      settings: HttpServiceCodegenSettings,
      side: HttpOutputTarget,
      namespacePackages: Boolean,
      additionalTemplatesDirectory: Option[String] = None): SqlValidated[HttpServiceCodegenSettings] = {
    val prefix = additionalTemplatesDirectory.map(dir => ConsumerTemplateDirectories.normalize(dir) + "/")

    def include(original: CodegenOutput): Boolean = original match {
      case t: CodegenOutput.CodegenTemplateBindingOutput =>
        val path  = prefix.fold(t.templatePath)(t.templatePath.stripPrefix)
        val owner = t.binding match {
          case SmithyBinding.Once                                          => Runtime
          case _: SmithyBinding.Model                                      => Models
          case _ if path.startsWith(HttpCodegenTemplatePaths.ModelsPrefix) => Models
          case _                                                           => side
        }
        !(namespacePackages && t.id == OutputId("python.http.models.init")) && (targets.isEmpty || targets(owner))
      case _: CodegenOutput.CodegenStaticOutput          => targets.isEmpty || targets(side)
    }
    val selected                                  = Option.when(targets.nonEmpty || namespacePackages)(settings.artifacts).traverse { outputs =>
      CodegenPlanner.internal.indexOutputs(outputs).leftMap(_.map(error => InvalidPluginConfig(error.message))).map {
        index =>
          // Keep the full chain for planner validation and override resolution.
          @scala.annotation.tailrec
          def selectedChain(output: CodegenOutput, seen: Set[OutputId]): Boolean =
            output.overrides.flatMap(index.byId.get) match {
              case Some(parent) if seen(parent.id) => targets.isEmpty || targets(side)
              case Some(parent)                    => selectedChain(parent, seen + output.id)
              case None                            => include(output)
            }
          outputs.filter(output => selectedChain(output, Set.empty))
      }
    }
    selected.map(artifacts =>
      settings.copy(
        sourceOutputDirectory = Some(sourceOutputDir),
        testOutputDirectory = Some(testOutputDir),
        packageNameOverride = packageName.orElse(settings.packageNameOverride),
        serviceFilter = services.map(_.toSet),
        selectedArtifacts = artifacts,
        tagFilter = tags,
        modelNamespaces = namespaces
      ))
  }
}

final case class HttpLanguageTarget(
    server: Option[HttpServerTarget],
    client: Option[HttpClientTarget],
    rootNamespace: Option[String],
    modelsPackageName: Option[String],
    outputs: List[HttpServiceOutputEntry],
    namespacePackages: Boolean = false
)

object HttpLanguageTarget {
  def parse(
      languageId: String,
      json: Json,
      defaults: PluginConfigDecoders.internal.TelemetryDefaults = PluginConfigDecoders.internal.TelemetryDefaults()
  ): SqlValidated[HttpLanguageTarget] = {
    import PluginConfigDecoders.given
    def member(name: String): Json = json.hcursor.downField(name).focus.getOrElse(Json.Null)
    val targetJson                 = json.mapObject(_.mapValues(_.mapObject(_.remove("openTelemetry"))))
    (
      PluginConfigDecoding
        .decode[PluginConfigDecoders.internal.HttpLanguageTargetJson](languageId, "http", targetJson)
        .andThen(_.toDomain(languageId)),
      defaults.resolve(languageId, ".http.server", member("server")),
      defaults.resolve(languageId, ".http.client", member("client"))
    ).mapN { (target, server, client) =>
      target.copy(
        server = target.server.map(_.copy(openTelemetry = server.effective)),
        client = target.client.map(_.copy(openTelemetry = client.effective))
      )
    }
  }

  private[plugin] def buildCodegenSettings(
      frameworkKey: String,
      openTelemetry: OpenTelemetrySettings,
      templateDirectory: String,
      rootNamespace: Option[String],
      packageNameOverride: Option[String],
      modelsPackageNameOverride: Option[String],
      emitModels: Boolean,
      sourceOutputDir: String,
      testOutputDir: String,
      artifacts: List[CodegenOutput],
      modelTemplateDirectory: Option[String],
      serviceFilter: Option[Set[String]] = None,
      validation: RequestValidationSettings = RequestValidationSettings()
  ): HttpServiceCodegenSettings =
    HttpServiceCodegenSettings(
      templateDirectory = templateDirectory,
      defaultFrameworkKey = frameworkKey,
      validation = validation,
      openTelemetry = openTelemetry,
      enabledFrameworkKeys = List(frameworkKey),
      sourceOutputDirectory = Some(sourceOutputDir),
      testOutputDirectory = Some(testOutputDir),
      artifacts = artifacts,
      rootNamespace = rootNamespace,
      packageNameOverride = packageNameOverride,
      modelsPackageNameOverride = modelsPackageNameOverride,
      emitModels = emitModels,
      modelTemplateDirectory = modelTemplateDirectory,
      serviceFilter = serviceFilter
    )

  /** Internal implementation surface — not part of the stable API; subject to change without notice. */
  object internal {
    def resolveFrameworkKey(
        languageId: String,
        configPath: String,
        templateDirectory: String,
        explicit: Option[String]
    ): SqlValidated[String] =
      explicit match {
        case Some(key) => key.validNel
        case None      =>
          CodegenOutputDeckLoader
            .load(templateDirectory, getClass.getClassLoader)
            .leftMap(_.map(error => InvalidPluginConfig(error.message)))
            .andThen { deck =>
              deck.defaultVariant match {
                case Some(key) => key.validNel
                case None      =>
                  deck.variants.keys.toList match {
                    case Nil           => "".validNel
                    case single :: Nil => single.validNel
                    case multiple      =>
                      SqlValidated.invalid(
                        InvalidPluginConfig(
                          s"smithplates.$languageId.$configPath requires an explicit selection but multiple variants " +
                            s"are available: ${multiple.sorted.mkString(", ")}"
                        )
                      )
                  }
              }
            }
      }

    def resolveClientLibraryKey(
        languageId: String,
        templateDirectory: String,
        explicit: Option[String]
    ): SqlValidated[String] =
      explicit match {
        case Some(key) => key.validNel
        case None      =>
          CodegenOutputDeckLoader
            .load(templateDirectory, getClass.getClassLoader)
            .leftMap(_.map(error => InvalidPluginConfig(error.message)))
            .andThen { deck =>
              deck.defaultVariant match {
                case Some(key) => key.validNel
                case None      =>
                  deck.variants.keys.filterNot(_.endsWith(".sync")).toList match {
                    case Nil           => "".validNel
                    case single :: Nil => single.validNel
                    case multiple      =>
                      SqlValidated.invalid(
                        InvalidPluginConfig(
                          s"smithplates.$languageId.http.client.httpLibrary requires an explicit selection but multiple " +
                            s"variants are available: ${multiple.sorted.mkString(", ")}"
                        )
                      )
                  }
              }
            }
      }

    def composedServerArtifacts(
        serverTemplateDirectory: String,
        modelsTemplateDirectory: String,
        frameworkKeys: List[String],
        emitModels: Boolean,
        additionalTemplatesDirectory: Option[String]
    ): SqlValidated[List[CodegenOutput]] =
      HttpServiceCodegenApiArtifacts
        .frameworkArtifacts(
          serverTemplateDirectory = serverTemplateDirectory,
          modelsTemplateDirectory = modelsTemplateDirectory,
          frameworkKeys = frameworkKeys,
          emitModels = emitModels
        )
        .andThen { bundled =>
          additionalTemplatesDirectory match {
            case None                => bundled.validNel
            case Some(additionalDir) =>
              ConsumerCodegenOutputs
                .additionalOutputs(additionalDir, frameworkKeys, getClass.getClassLoader)
                .map(ConsumerCodegenOutputs.compose(bundled, _))
          }
        }
        .leftMap(_.map(error => InvalidPluginConfig(error.message)))

    def composedClientArtifacts(
        clientTemplateDirectory: String,
        modelsTemplateDirectory: String,
        libraryKeys: List[String],
        emitModels: Boolean,
        additionalTemplatesDirectory: Option[String]
    ): SqlValidated[List[CodegenOutput]] =
      (
        HttpClientCodegenApiArtifacts.libraryArtifacts(clientTemplateDirectory, libraryKeys),
        if (emitModels) {
          HttpServiceCodegenApiArtifacts.modelArtifacts(modelsTemplateDirectory)
        } else {
          List.empty[CodegenOutput].validNel
        }
      ).mapN(_ ++ _)
        .andThen { bundled =>
          additionalTemplatesDirectory match {
            case None                => bundled.validNel
            case Some(additionalDir) =>
              ConsumerCodegenOutputs
                .additionalOutputs(additionalDir, libraryKeys, getClass.getClassLoader)
                .map(ConsumerCodegenOutputs.compose(bundled, _))
          }
        }
        .leftMap(_.map(error => InvalidPluginConfig(error.message)))
  }
}
