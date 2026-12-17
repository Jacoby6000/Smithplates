package com.jacoby6000.smithplates.http.service.renderer

import cats.syntax.all.*
import com.jacoby6000.smithplates.codegen.core.CodegenValidated
import com.jacoby6000.smithplates.codegen.core.CodegenValidated.*
import com.jacoby6000.smithplates.codegen.core.CodegenValidationError
import com.jacoby6000.smithplates.codegen.core.Model as CodegenModel
import com.jacoby6000.smithplates.codegen.core.ModelId
import com.jacoby6000.smithplates.codegen.core.ModelSet
import com.jacoby6000.smithplates.codegen.core.OperationModel
import com.jacoby6000.smithplates.codegen.core.ServiceModel
import com.jacoby6000.smithplates.codegen.core.TemplateRenderFailed
import com.jacoby6000.smithplates.codegen.core.TypeUsageAnalyzer
import com.jacoby6000.smithplates.codegen.core.planning.ArtifactKind
import com.jacoby6000.smithplates.codegen.core.planning.CodegenOutput.CodegenTemplateBindingOutput
import com.jacoby6000.smithplates.codegen.core.planning.CodegenPlanner
import com.jacoby6000.smithplates.codegen.core.planning.CodegenTemplatePaths
import com.jacoby6000.smithplates.codegen.core.planning.ResolvedArtifact
import com.jacoby6000.smithplates.codegen.core.planning.SmithyBinding
import com.jacoby6000.smithplates.codegen.core.planning.TemplateRenderer
import com.jacoby6000.smithplates.codegen.core.planning.TemplateView
import com.jacoby6000.smithplates.codegen.core.strategy.Conventions
import com.jacoby6000.smithplates.codegen.core.strategy.config.LanguageBaseConfig
import com.jacoby6000.smithplates.http.HttpValidated
import com.jacoby6000.smithplates.http.codegen.HttpCoreModelExtractor
import com.jacoby6000.smithplates.http.codegen.HttpInputMemberBindingMeta
import com.jacoby6000.smithplates.http.codegen.HttpMeta
import com.jacoby6000.smithplates.http.codegen.HttpOperationMeta
import com.jacoby6000.smithplates.http.codegen.HttpServiceMeta
import com.jacoby6000.smithplates.http.model.HttpServiceIr
import com.jacoby6000.smithplates.http.model.InvalidHttpService
import software.amazon.smithy.model.Model
import software.amazon.smithy.model.shapes.ShapeId
import software.amazon.smithy.model.traits.HttpBearerAuthTrait

/** Share extraction across output entries, after target-specific prevalidation. */
final class HttpServiceCodegenRenderer(model: Model, serviceIr: Option[HttpServiceIr] = None) {
  import HttpServiceCodegenRenderer.internal

  lazy val extracted = internal.toHttpValidated(
    serviceIr.fold(HttpCoreModelExtractor.extract(model))(ir => HttpCoreModelExtractor.extractValidated(model, ir)))

  private val validations = new java.util.concurrent.ConcurrentHashMap[RequestValidationSettings, HttpRequestValidation]
  private val baseConfigs = new java.util.concurrent.ConcurrentHashMap[String, CodegenValidated[LanguageBaseConfig]]

  def render(settings: HttpServiceCodegenSettings): HttpValidated[List[HttpCodegenArtifact]] =
    render(settings, deckValidated = false)

  private[smithplates] def render(
      settings: HttpServiceCodegenSettings,
      deckValidated: Boolean
  ): HttpValidated[List[HttpCodegenArtifact]] =
    RustHttpCapabilities.prevalidate(model, settings).andThen { _ =>
      val resource = HttpCodegenLanguageConventions.baseConfigResource(settings)
      val config   = baseConfigs.computeIfAbsent(resource, HttpCodegenLanguageConventions.loadResource(_))
      (
        extracted,
        internal.toHttpValidated(HttpCodegenLanguageConventions.codegenSettings(settings, config))
      ).mapN((_, _)).andThen { case ((modelSet, services), codegenSettings) =>
        val selected                       = internal.filterServices(services, settings.serviceFilter)
        val filteredServices               =
          if (settings.tagFilter.isEmpty) selected
          else
            selected.flatMap { service =>
              val operations = service.operations.filter(_.meta.tags.exists(settings.tagFilter))
              Option.when(operations.nonEmpty)(service.copy(operations = operations))
            }
        val needsModels                    = RustHttpCapabilities.internal.isBundledClient(settings) || settings.planningArtifacts.exists {
          case t: CodegenTemplateBindingOutput => t.binding.isInstanceOf[SmithyBinding.Model]
          case _                               => false
        }
        lazy val emittableModels           =
          if (needsModels)
            internal.emittableModelSet(
              modelSet,
              filteredServices,
              settings.tagFilter.nonEmpty,
              settings.modelNamespaces)
          else modelSet
        val scopedServices                 =
          filteredServices.filter(s => settings.modelNamespaces.isEmpty || settings.modelNamespaces(s.id.namespace))
        val tagMiss                        = settings.tagFilter.nonEmpty && filteredServices.isEmpty
        val plannerChecksFullDeck          = !tagMiss && settings.selectedArtifactIds.isEmpty
        val deckCheck: HttpValidated[Unit] =
          if (deckValidated || plannerChecksFullDeck) ().validNel
          else internal.toHttpValidated(settings.indexedArtifacts).void
        deckCheck.andThen { _ =>
          if (tagMiss) List.empty[HttpCodegenArtifact].validNel
          else
            (
              internal.validateHttpCapabilities(filteredServices, settings, codegenSettings.conventions),
              RustHttpCapabilities.validate(
                model,
                emittableModels,
                modelSet,
                filteredServices,
                settings,
                codegenSettings.conventions)
            ).mapN((_, lengths) => lengths).andThen { lengths =>
              // Request exports must agree across roots, regardless of the current service or tag filter.
              val validation =
                if (settings.defaultFrameworkKey == "fastapi")
                  validations.computeIfAbsent(
                    settings.validation,
                    key => HttpRequestValidation(model, modelSet, services.flatMap(_.operations), key))
                else HttpRequestValidation.empty
              internal
                .toHttpValidated(
                  CodegenPlanner.plan(
                    settings.planningArtifacts,
                    emittableModels,
                    scopedServices,
                    codegenSettings,
                    internal.HttpPlannerTemplateRenderer(settings, validation, lengths),
                    resolutionModels = Some(modelSet)
                  )
                )
                .map(_.map(internal.httpArtifact))
            }
        }
      }
    }

}

object HttpServiceCodegenRenderer {
  def render(model: Model, settings: HttpServiceCodegenSettings): HttpValidated[List[HttpCodegenArtifact]] =
    new HttpServiceCodegenRenderer(model).render(settings)

  /** Internal implementation surface — not part of the stable API; subject to change without notice. */
  object internal {
    final case class HttpPlannerTemplateRenderer(
        settings: HttpServiceCodegenSettings,
        validation: HttpRequestValidation,
        rustRequestLengths: RustRequestLengths.Plans)
        extends TemplateRenderer {
      def render[S, M](templatePath: String, view: TemplateView[S, M]): CodegenValidated[String] =
        view.subject match {
          case _: ServiceModel[?, ?] | _: CodegenPlanner.internal.OperationGroupSubject[?, ?] | _: CodegenModel[?] |
              _: CodegenPlanner.internal.ModelAllSubject[?] | () =>
            renderNeutralTemplate(settings, templatePath, view, validation, rustRequestLengths)
          case unsupported =>
            TemplateRenderFailed(
              templatePath,
              s"unsupported HTTP template subject: ${unsupported.getClass.getName}"
            ).invalidNel
        }
    }

    def emittableModelSet(
        modelSet: ModelSet[HttpMeta],
        services: List[ServiceModel[HttpServiceMeta, HttpOperationMeta]],
        restrictToOperations: Boolean = false,
        namespaces: Set[String] = Set.empty
    ): ModelSet[HttpMeta] = {
      val emittedModelIds = services.flatMap(_.meta.feature.emittedModelIds).toSet
      val ids             =
        if (!restrictToOperations) emittedModelIds
        else {
          val usage                                                              = TypeUsageAnalyzer.default
          val roots                                                              = services.flatMap { service =>
            service.meta.feature.serviceErrors.map(_.id) ++ service.operations.flatMap { op =>
              usage.usedTypes(op).map(_.id) ++ op.meta.feature.responseVariants.flatMap(_.modelShapeId)
            }
          }
          @scala.annotation.tailrec
          def reachable(pending: Set[ModelId], seen: Set[ModelId]): Set[ModelId] =
            if (pending.isEmpty) seen
            else {
              val next = pending.flatMap(id => modelSet.resolve(id).toList.flatMap(m => usage.usedTypes(m).map(_.id)))
              reachable(next -- seen -- pending, seen ++ pending)
            }
          emittedModelIds.intersect(reachable(roots.toSet, Set.empty))
        }
      ModelSet(modelSet.all.filter(m => ids(m.id) && (namespaces.isEmpty || namespaces(m.id.namespace))))
    }

    def filterServices(
        services: List[ServiceModel[HttpServiceMeta, HttpOperationMeta]],
        serviceFilter: Option[Set[String]]
    ): List[ServiceModel[HttpServiceMeta, HttpOperationMeta]] =
      serviceFilter match {
        case None               => services
        case Some(allowedNames) =>
          services.filter { service =>
            val fullName = s"${service.id.namespace}#${service.id.name}"
            allowedNames.contains(service.id.name) || allowedNames.contains(fullName)
          }
      }

    def validateHttpCapabilities(
        services: List[ServiceModel[HttpServiceMeta, HttpOperationMeta]],
        settings: HttpServiceCodegenSettings,
        conventions: Conventions
    ): HttpValidated[Unit] = {
      val restAuth        = supportsRestAuthentication(settings)
      val bundledPython   = restAuth && Set("fastapi", "httpx", "httpx2").contains(settings.defaultFrameworkKey)
      val injectTrace     = settings.openTelemetry.traces && Set("httpx", "httpx2").contains(settings.defaultFrameworkKey)
      val nonBinaryClient = Set("typescript/src/http/client", "rust/src/http/client")(
        settings.templateDirectory.stripPrefix("classpath:").stripPrefix("/"))
      val errors          = services.flatMap { service =>
        val websocketErrors = service.operations
          .filter { operation =>
            val schemes = HttpNeutralServiceTemplateAttributes.operationAuthSchemeIds(operation)
            operation.meta.feature.websocket.isDefined && schemes.nonEmpty &&
            (!bundledPython || schemes.exists(_ != HttpBearerAuthTrait.ID.toString))
          }
          .map { operation =>
            InvalidHttpService(
              ShapeId.from(s"${service.id.namespace}#${service.id.name}"),
              s"authenticated WebSocket operation '${operation.id.name}' is not supported; " +
                "only bundled Python FastAPI, HTTPX and HTTPX2 targets support bearer authentication on WebSockets"
            )
          }
        val targetErrors    =
          if (restAuth) {
            Nil
          } else {
            val authenticatedRestOperations = service.operations.filter(operation =>
              operation.meta.feature.websocket.isEmpty &&
                HttpNeutralServiceTemplateAttributes.operationAuthSchemeIds(operation).nonEmpty)
            authenticatedRestOperations.map { operation =>
              InvalidHttpService(
                ShapeId.from(s"${service.id.namespace}#${service.id.name}"),
                s"authenticated REST operation '${operation.id.name}' is not supported by HTTP target " +
                  s"'${settings.defaultFrameworkKey}' from '${settings.templateDirectory}'"
              )
            }
          }
        val bindingErrors   =
          if (bundledPython && service.operations.exists(op =>
              HttpNeutralServiceTemplateAttributes.operationAuthSchemeIds(op).nonEmpty)) {
            service.operations
              .flatMap(op =>
                HttpNeutralServiceTemplateAttributes.operationBindingKeys(conventions, op.id.name).map(_ -> op))
              .groupMap(_._1)(_._2)
              .toList
              .sortBy(_._1)
              .collect {
                case (key, ops)
                    if ops.distinctBy(HttpNeutralServiceTemplateAttributes.operationAuthAlternatives).size > 1 =>
                  val names = ops.map(_.id.name)
                  InvalidHttpService(
                    ShapeId.from(s"${service.id.namespace}#${service.id.name}"),
                    s"ambiguous Python auth binding '$key' for operations ${names.mkString(", ")}"
                  )
              }
          } else Nil
        val parameterErrors =
          if (bundledPython) {
            import HttpNeutralRouteGroupTemplateAttributes.internal.flattenedMemberNames
            service.operations.filter(_.meta.feature.websocket.isEmpty).flatMap { op =>
              flattenedMemberNames(op).groupBy(conventions.memberName).toList.sortBy(_._1).collect {
                case (name, names) if names.size > 1 =>
                  InvalidHttpService(
                    ShapeId.from(s"${service.id.namespace}#${service.id.name}"),
                    s"ambiguous Python parameter '$name' on '${op.id.name}' for members ${names.sorted.mkString(", ")}"
                  )
              }
            }
          } else Nil
        val payloadErrors   = service.operations.collect {
          case op if op.meta.feature.signatureMember.isDefined && !bundledPython                                 =>
            InvalidHttpService(
              ShapeId.from(s"${service.id.namespace}#${service.id.name}"),
              s"@signedBy on '${op.id.name}' requires bundled Python FastAPI, HTTPX or HTTPX2 without overrides"
            )
          case op if injectTrace && signedOrBinary(op.meta.feature) && usesTraceHeader(service.meta.feature, op) =>
            InvalidHttpService(
              ShapeId.from(s"${service.id.namespace}#${service.id.name}"),
              s"signed or binary operation '${op.id.name}' cannot use TraceParent or TraceState headers with client tracing"
            )
          case op
              if nonBinaryClient && (op.meta.feature.requestBlob.isDefined || op.meta.feature.responseBlob.isDefined) =>
            InvalidHttpService(
              ShapeId.from(s"${service.id.namespace}#${service.id.name}"),
              s"blob HTTP payload on '${op.id.name}' is unsupported by '${settings.defaultFrameworkKey}'"
            )
          case op if op.meta.feature.uriPattern.contains('?') && signedOrBinary(op.meta.feature)                 =>
            InvalidHttpService(
              ShapeId.from(s"${service.id.namespace}#${service.id.name}"),
              s"signed or binary operation '${op.id.name}' cannot use URI query literals; use @httpQuery"
            )
          case op
              if op.meta.feature.responseBlob.isDefined && op.meta.feature.responseVariants.exists(v =>
                v.statusCode == op.meta.feature.successStatus && v.headerBindings.nonEmpty) =>
            InvalidHttpService(
              ShapeId.from(s"${service.id.namespace}#${service.id.name}"),
              s"blob response on '${op.id.name}' cannot be combined with dynamic response headers"
            )
        }
        websocketErrors ++ targetErrors ++ bindingErrors ++ parameterErrors ++ payloadErrors
      }
      errors match {
        case Nil          => ().validNel
        case head :: tail => cats.data.Validated.Invalid(cats.data.NonEmptyList(head, tail))
      }
    }

    def signedOrBinary(feature: HttpOperationMeta): Boolean =
      feature.signatureMember.isDefined || feature.requestBlob.isDefined || feature.responseBlob.isDefined

    def usesTraceHeader(service: HttpServiceMeta, op: OperationModel[HttpOperationMeta]): Boolean = {
      import HttpNeutralServiceTemplateAttributes.*
      def reserved(key: String): Boolean = key.equalsIgnoreCase("traceparent") || key.equalsIgnoreCase("tracestate")
      val active                         = operationAuthSchemeIds(op)
      op.meta.feature.inputMembers.exists { member =>
        member.binding match {
          case HttpInputMemberBindingMeta.Header(key) => reserved(key)
          case _                                      => false
        }
      } || service.authSchemes.exists { scheme =>
        active.contains(authSchemeId(scheme)) && authSchemeLocation(scheme) == "header" && reserved(
          authSchemeName(scheme))
      }
    }

    def supportsRestAuthentication(settings: HttpServiceCodegenSettings): Boolean = {
      val templateDirectory = settings.templateDirectory.stripPrefix("classpath:").stripPrefix("/")
      val bundledTarget     = (templateDirectory, settings.defaultFrameworkKey) match {
        case ("python/src/http/server", "fastapi")   => true
        case ("python/src/http/client", "httpx")     => true
        case ("python/src/http/client", "httpx2")    => true
        case ("typescript/src/http/client", "fetch") => true
        case ("rust/src/http/client", "reqwest")     => true
        case _                                       => false
      }
      bundledTarget && !settings.artifacts.exists(_.overrides.nonEmpty)
    }

    def renderNeutralTemplate[S, M](
        settings: HttpServiceCodegenSettings,
        templatePath: String,
        view: TemplateView[S, M],
        validation: HttpRequestValidation,
        rustRequestLengths: RustRequestLengths.Plans
    ): CodegenValidated[String] =
      renderTemplateAttributes(
        settings,
        templatePath,
        Map(
          "ctx"                -> view,
          "httpLibrary"        -> settings.defaultFrameworkKey,
          "validation"         -> validation,
          "rustRequestLengths" -> rustRequestLengths
        )
      )

    def renderTemplateAttributes(
        settings: HttpServiceCodegenSettings,
        templatePath: String,
        attributes: Map[String, Any]
    ): CodegenValidated[String] =
      try {
        val bundledTemplateRoot = settings.templateDirectory.stripPrefix("classpath:")
        val content             =
          if (!templatePath.endsWith(".ssp")) {
            if (CodegenTemplatePaths.isFileQualified(templatePath)) {
              java.nio.file.Files.readString(java.nio.file.Paths.get(CodegenTemplatePaths.filePath(templatePath)))
            } else {
              val resourceSettings =
                settings.copy(templateDirectory = resolvedTemplateDirectory(settings, templatePath))
              ScalateSspTemplateEngine.readClasspathResource(
                resolveTemplatePath(resourceSettings, stripTemplateDirectoryPrefix(templatePath)))
            }
          } else if (CodegenTemplatePaths.isFileQualified(templatePath)) {
            ScalateSspTemplateEngine.renderFilesystemTemplate(
              CodegenTemplatePaths.filePath(templatePath),
              bundledTemplateRoot,
              attributes
            )
          } else {
            val isAdditionalClasspathTemplate =
              CodegenTemplatePaths.isClasspathQualified(templatePath) &&
                !templatePath.stripPrefix("classpath:").startsWith(s"$bundledTemplateRoot/")
            val templateRoot                  =
              if (isAdditionalClasspathTemplate) {
                bundledTemplateRoot
              } else {
                resolvedTemplateDirectory(settings, templatePath).stripPrefix("classpath:")
              }
            val templateSettings              = settings.copy(templateDirectory = s"classpath:$templateRoot")
            val resolvedPath                  =
              if (CodegenTemplatePaths.isClasspathQualified(templatePath)) {
                templatePath
              } else {
                resolveTemplatePath(templateSettings, stripTemplateDirectoryPrefix(templatePath))
              }
            ScalateSspTemplateEngine.renderClasspathTemplateAttributes(
              resolvedPath,
              attributes,
              Some(templateRoot)
            )
          }
        CodegenValidated.valid(content)
      } catch {
        case error: Exception =>
          TemplateRenderFailed(
            templatePath,
            Option(error.getMessage).getOrElse(error.getClass.getSimpleName)
          ).invalidNel
      }

    def resolveTemplatePath(settings: HttpServiceCodegenSettings, template: String): String =
      if (CodegenTemplatePaths.isClasspathQualified(template)) {
        template
      } else {
        val baseDirectory = settings.templateDirectory.stripPrefix("classpath:")
        val normalized    = if (baseDirectory.endsWith("/")) baseDirectory else s"$baseDirectory/"
        s"classpath:$normalized$template"
      }

    def resolvedTemplateDirectory(
        settings: HttpServiceCodegenSettings,
        templatePath: String
    ): String =
      if (CodegenTemplatePaths.isClasspathQualified(templatePath)) {
        templatePath.stripPrefix("classpath:").split("/").dropRight(1).mkString("/")
      } else {
        HttpCodegenTemplatePaths.resolvedTemplateDirectory(
          settings.templateDirectory,
          settings.resolvedModelTemplateDirectory,
          templatePath
        )
      }

    def stripTemplateDirectoryPrefix(templatePath: String): String =
      if (CodegenTemplatePaths.isClasspathQualified(templatePath)) {
        templatePath.stripPrefix("classpath:").split("/").last
      } else {
        HttpCodegenTemplatePaths.stripTemplateDirectoryPrefix(templatePath)
      }

    def httpArtifact(artifact: ResolvedArtifact): HttpCodegenArtifact =
      HttpCodegenArtifact(
        relativePath = artifact.relativePath,
        content = artifact.content,
        kind = artifactKind(artifact.kind)
      )

    def artifactKind(kind: ArtifactKind): HttpServiceCodegenArtifactKind =
      kind match {
        case ArtifactKind.Src  => HttpServiceCodegenArtifactKind.Src
        case ArtifactKind.Test => HttpServiceCodegenArtifactKind.Test
      }

    def toHttpValidated[A](value: CodegenValidated[A]): HttpValidated[A] =
      value.leftMap(errors => errors.map(codegenError))

    def codegenError(error: CodegenValidationError): InvalidHttpService =
      InvalidHttpService(
        ShapeId.from("smithplates.codegen.http#HttpCodegen"),
        error.message
      )
  }
}
