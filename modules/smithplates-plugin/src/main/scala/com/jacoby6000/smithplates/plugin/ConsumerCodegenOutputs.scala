package com.jacoby6000.smithplates.plugin

import com.jacoby6000.smithplates.codegen.core.CodegenValidated
import com.jacoby6000.smithplates.codegen.core.planning.CodegenOutput
import com.jacoby6000.smithplates.codegen.core.planning.CodegenTemplatePaths
import com.jacoby6000.smithplates.codegen.core.planning.OpenTelemetrySettings
import com.jacoby6000.smithplates.codegen.core.planning.config.CodegenOutputDeckLoader
import com.jacoby6000.smithplates.sql.SqlValidated
import com.jacoby6000.smithplates.sql.model.InvalidPluginConfig

/** Loads a consumer `additionalTemplatesDirectory` deck and appends its outputs to the bundled deck.
  *
  * A consumer directory ships an `outputs.json` beside its templates, exactly like a bundled language template root.
  * Its outputs are appended after the bundled outputs; the
  * [[com.jacoby6000.smithplates.codegen.core.planning.CodegenPlanner]] then resolves `overrides` by id and rejects
  * duplicate resolved paths. Because the consumer templates live under a different directory than the bundled ones,
  * each output's template/resource path is rewritten to an absolute `classpath:` or `file:` path anchored at the
  * additional directory so renderers resolve it against that directory.
  */
object ConsumerCodegenOutputs {
  def withTelemetry(languageId: String, settings: OpenTelemetrySettings, variants: List[String])(
      outputs: List[CodegenOutput]
  ): SqlValidated[List[CodegenOutput]] =
    if (!settings.enabled) SqlValidated.valid(outputs)
    else {
      val directory = s"classpath:$languageId/src/telemetry"
      CodegenOutputDeckLoader
        .load(directory, getClass.getClassLoader)
        .andThen(_.forEnabled(variants))
        .map(helpers => outputs ++ helpers.map(qualify(directory, _)))
        .leftMap(_.map(error => InvalidPluginConfig(error.message)))
    }

  def compose(bundled: List[CodegenOutput], additional: List[CodegenOutput]): List[CodegenOutput] =
    bundled ++ additional

  /** Loads the additional directory's deck (tolerating missing variants) and qualifies each output's template path. */
  def additionalOutputs(
      additionalTemplatesDirectory: String,
      enabledKeys: List[String],
      classLoader: ClassLoader
  ): CodegenValidated[List[CodegenOutput]] = {
    val normalizedDirectory = ConsumerTemplateDirectories.normalize(additionalTemplatesDirectory)
    CodegenOutputDeckLoader
      .load(normalizedDirectory, classLoader)
      .map(deck => deck.forAvailable(enabledKeys).map(qualify(normalizedDirectory, _)))
  }

  /** Rewrites a consumer output's relative template/resource path to an absolute `classpath:` or `file:` path anchored
    * at the additional directory, so it is resolved against that directory rather than the bundled template root.
    */
  def qualify(additionalTemplatesDirectory: String, output: CodegenOutput): CodegenOutput = {
    val base = normalizedBase(additionalTemplatesDirectory)
    output match {
      case template: CodegenOutput.CodegenTemplateBindingOutput =>
        template.copy(templatePath = absolutePath(base, template.templatePath))
      case static: CodegenOutput.CodegenStaticOutput            =>
        static.copy(filePath = absolutePath(base, static.filePath))
    }
  }

  def isAdditionalTemplatePath(templatePath: String): Boolean =
    CodegenTemplatePaths.isQualified(templatePath)

  private def normalizedBase(additionalTemplatesDirectory: String): String =
    ConsumerTemplateDirectories.normalize(additionalTemplatesDirectory)

  private def absolutePath(base: String, relative: String): String =
    if (CodegenTemplatePaths.isQualified(relative)) {
      relative
    } else {
      s"$base/${relative.stripPrefix("/")}"
    }
}
