package com.jacoby6000.smithplates.plugin

import cats.syntax.all.*
import com.jacoby6000.smithplates.http.model.HttpServiceIr
import com.jacoby6000.smithplates.http.service.renderer.HttpServiceCodegenSettings
import com.jacoby6000.smithplates.sql.SqlValidated

final case class SmithplatesHttpSettings(
    languageTargets: Map[String, SmithplatesHttpLanguageTarget]
) {
  def toServerCodegenSettings(
      languageId: String,
      serviceIr: HttpServiceIr,
      sourceOutputDir: String,
      testOutputDir: String,
      serviceFilter: Option[Set[String]] = None
  ): SqlValidated[Option[HttpServiceCodegenSettings]] = {
    val _ = serviceIr // Retained for caller compatibility.
    languageTargets.get(languageId) match {
      case None           => Option.empty[HttpServiceCodegenSettings].validNel
      case Some(language) =>
        SmithplatesHttpSettings.internal.toServerCodegenSettings(
          languageId,
          language.target,
          sourceOutputDir,
          testOutputDir,
          serviceFilter)
    }
  }

  def toClientCodegenSettings(
      languageId: String,
      serviceIr: HttpServiceIr,
      sourceOutputDir: String,
      testOutputDir: String,
      serviceFilter: Option[Set[String]] = None
  ): SqlValidated[Option[HttpServiceCodegenSettings]] = {
    val _ = serviceIr // Retained for caller compatibility.
    languageTargets.get(languageId) match {
      case None           => Option.empty[HttpServiceCodegenSettings].validNel
      case Some(language) =>
        SmithplatesHttpSettings.internal.toClientCodegenSettings(
          languageId,
          language.target,
          sourceOutputDir,
          testOutputDir,
          serviceFilter)
    }
  }
}

object SmithplatesHttpSettings {
  def validate(settings: SmithplatesHttpSettings): SqlValidated[SmithplatesHttpSettings] =
    settings.languageTargets.toList
      .traverse { case (languageId, languageTarget) =>
        internal.validateTarget(languageId, languageTarget)
      }
      .map(_ => settings)

  /** Internal implementation surface — not part of the stable API; subject to change without notice. */
  object internal {
    def toServerCodegenSettings(
        languageId: String,
        target: HttpLanguageTarget,
        sourceOutputDir: String,
        testOutputDir: String,
        serviceFilter: Option[Set[String]]
    ): SqlValidated[Option[HttpServiceCodegenSettings]] =
      target.server.traverse { side =>
        side.toCodegenSettings(
          languageId = languageId,
          routeGroupTags = Nil,
          rootNamespace = PluginConstants.resolvedRootNamespace(languageId, target.rootNamespace),
          modelsPackageNameOverride = target.modelsPackageName,
          emitModels = true,
          sourceOutputDir = sourceOutputDir,
          testOutputDir = testOutputDir,
          serviceFilter = serviceFilter
        )
      }

    def toClientCodegenSettings(
        languageId: String,
        target: HttpLanguageTarget,
        sourceOutputDir: String,
        testOutputDir: String,
        serviceFilter: Option[Set[String]]
    ): SqlValidated[Option[HttpServiceCodegenSettings]] =
      target.client.traverse { side =>
        side.toCodegenSettings(
          languageId = languageId,
          routeGroupTags = Nil,
          rootNamespace = PluginConstants.resolvedRootNamespace(languageId, target.rootNamespace),
          modelsPackageNameOverride = target.modelsPackageName,
          emitModels = target.server.isEmpty,
          sourceOutputDir = sourceOutputDir,
          testOutputDir = testOutputDir,
          serviceFilter = serviceFilter
        )
      }

    def validateTarget(
        languageId: String,
        languageTarget: SmithplatesHttpLanguageTarget
    ): SqlValidated[Unit] =
      internal.validateTarget(languageId, languageTarget.target, languageTarget.enableExternalTemplates)

    def validateTarget(
        languageId: String,
        target: HttpLanguageTarget,
        enableExternalTemplates: Boolean
    ): SqlValidated[Unit] =
      (
        target.server match {
          case None         => ().validNel
          case Some(server) =>
            (
              HttpLanguageTargetTemplateValidator.validateServer(languageId, server),
              ConsumerCodegenOutputValidator.validateHttpServerAdditionalDeck(
                languageId = languageId,
                target = server,
                enableExternalTemplates = enableExternalTemplates
              )
            ).mapN((_, _) => ())
        },
        target.client match {
          case None         => ().validNel
          case Some(client) =>
            (
              HttpLanguageTargetTemplateValidator.validateClient(
                languageId,
                client,
                emitModels = target.server.isEmpty
              ),
              ConsumerCodegenOutputValidator.validateHttpClientAdditionalDeck(
                languageId = languageId,
                target = client,
                emitModels = target.server.isEmpty,
                enableExternalTemplates = enableExternalTemplates
              )
            ).mapN((_, _) => ())
        }
      ).mapN((_, _) => ())
  }
}
