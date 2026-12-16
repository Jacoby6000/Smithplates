package com.jacoby6000.smithplates.sql.service.renderer

import com.jacoby6000.smithplates.scalate.FilesystemClasspathHybridResourceLoader
import com.jacoby6000.smithplates.scalate.PreambleTemplateRootResourceLoader
import com.jacoby6000.smithplates.scalate.ScalateTemplatePaths
import com.jacoby6000.smithplates.scalate.precompiler.ConfiguredTemplateEngine
import com.jacoby6000.smithplates.scalate.precompiler.ScalateTemplatePrecompiler
import org.fusesource.scalate.Template
import org.fusesource.scalate.TemplateEngine

import java.nio.file.Paths
import java.util.concurrent.ConcurrentHashMap

object ScalateSspTemplateEngine {
  def readClasspathResource(resourceClasspath: String): String = {
    val resourcePath = ScalateTemplatePaths.normalizeResourcePath(
      ScalateTemplatePaths.normalizeClasspathUri(resourceClasspath)
    )
    ScalateTemplatePaths.normalizeRenderedOutput(internal.readClasspathTemplate(resourcePath))
  }

  def classpathResourceExists(resourcePath: String): Boolean = {
    val normalized = ScalateTemplatePaths.normalizeResourcePath(resourcePath)
    Option(getClass.getResource(normalized)).isDefined
  }

  def renderClasspathTemplate(
      templateClasspath: String,
      view: SqlNeutralServiceTemplateAttributes.ServiceView,
      templateRoot: Option[String] = None
  ): String = {
    val normalizedTemplatePath = ScalateTemplatePaths.normalizeClasspathUri(templateClasspath)
    val resolvedTemplateRoot   =
      templateRoot
        .map(ScalateTemplatePaths.normalizeTemplateRoot)
        .getOrElse(internal.inferTemplateRoot(normalizedTemplatePath))
    val templateUri            =
      ScalateTemplatePaths.templateUriRelativeToRoot(normalizedTemplatePath, resolvedTemplateRoot)
    val engine                 = internal.templateEngine(resolvedTemplateRoot, Some(resolvedTemplateRoot))
    val template               = internal.compiledTemplateCache.computeIfAbsent(
      s"$resolvedTemplateRoot:$templateUri",
      _ => engine.load(templateUri)
    )
    val renderedBody           =
      ScalateTemplatePaths.normalizeRenderedOutput(
        engine.layout(
          templateUri,
          template,
          internal.toObjectMap(Map("ctx" -> view))
        )
      )
    internal.prependGeneratedFileHeader(
      view,
      resolvedTemplateRoot,
      renderedBody
    )
  }

  def renderFilesystemTemplate(
      filesystemTemplatePath: String,
      bundledTemplateRoot: String,
      view: SqlNeutralServiceTemplateAttributes.ServiceView
  ): String = {
    val normalizedBundledRoot = ScalateTemplatePaths.normalizeTemplateRoot(bundledTemplateRoot)
    val filesystemTemplate    = Paths.get(filesystemTemplatePath)
    val templateUri           = filesystemTemplate.getFileName.toString
    val engine                = internal.filesystemTemplateEngine(
      bundledTemplateRoot = normalizedBundledRoot,
      filesystemTemplate = filesystemTemplate
    )
    val template              = internal.compiledTemplateCache.computeIfAbsent(
      s"file:$filesystemTemplatePath:$normalizedBundledRoot:$templateUri",
      _ => engine.load(templateUri)
    )
    val renderedBody          =
      ScalateTemplatePaths.normalizeRenderedOutput(
        engine.layout(
          templateUri,
          template,
          internal.toObjectMap(Map("ctx" -> view))
        )
      )
    internal.prependGeneratedFileHeader(
      view,
      normalizedBundledRoot,
      renderedBody
    )
  }

  def renderClasspathPartial(
      templateRoot: String,
      partialReference: String,
      attributes: Map[String, Any]
  ): String = {
    val resolvedTemplateRoot = ScalateTemplatePaths.normalizeTemplateRoot(templateRoot)
    val partialUri           = ScalateTemplatePaths.partialUriRelativeToRoot(partialReference)
    val engine               = internal.templateEngine(resolvedTemplateRoot, Some(resolvedTemplateRoot))
    val template             = internal.compiledTemplateCache.computeIfAbsent(
      s"$resolvedTemplateRoot:$partialUri",
      _ => engine.load(partialUri)
    )
    ScalateTemplatePaths.normalizeRenderedOutput(
      engine.layout(partialUri, template, internal.toObjectMap(attributes))
    )
  }

  /** Builds a template engine configured exactly like the runtime engine for ahead-of-time precompilation. Reusing this
    * factory guarantees the precompiled class names (driven by `packagePrefix`, bindings and template URI) match what
    * the runtime [[org.fusesource.scalate.TemplateEngine]] resolves.
    */
  def precompilationEngine(templateRoot: String): TemplateEngine = {
    val normalized = ScalateTemplatePaths.normalizeTemplateRoot(templateRoot)
    internal.templateEngine(normalized, Some(normalized))
  }

  /** Internal implementation surface — not part of the stable API; subject to change without notice. */
  object internal {
    val compiledTemplateCache: ConcurrentHashMap[String, Template] = new ConcurrentHashMap[String, Template]()
    val baseContextBindingPreamble: String                         =
      """<% def isTruthy(value: Any): Boolean = com.jacoby6000.smithplates.sql.service.renderer.ScalateTemplateHelpers.isTruthy(value) %>
"""

    def prependGeneratedFileHeader(
        view: SqlNeutralServiceTemplateAttributes.ServiceView,
        templateRoot: String,
        renderedBody: String
    ): String = {
      val _           = templateRoot
      val trimmedBody = renderedBody.stripTrailing()
      if (trimmedBody.isEmpty) {
        trimmedBody
      } else if (trimmedBody.startsWith(s"${view.commentPrefix} Bundled ")) {
        // Namespace-wide helpers carry their own service-independent header.
        s"$trimmedBody\n"
      } else {
        val header =
          ScalateTemplateHelpers.generatedFileHeader(
            SqlNeutralServiceTemplateAttributes.serviceMeta(view).serviceShapeId,
            view.commentPrefix
          )
        s"$header\n$trimmedBody\n"
      }
    }

    def templateEngine(normalizedTemplateRoot: String, templateRoot: Option[String]): TemplateEngine = {
      val created = new ConfiguredTemplateEngine(normalizedTemplateRoot)
      created.allowCaching = true
      created.allowReload = false
      created.escapeMarkup = false
      created.packagePrefix = ScalateTemplatePrecompiler.packagePrefix(normalizedTemplateRoot)
      created.resourceLoader = new PreambleTemplateRootResourceLoader(
        getClass.getClassLoader,
        normalizedTemplateRoot,
        contextBindingPreamble(normalizedTemplateRoot, templateRoot)
      )
      created
    }

    def filesystemTemplateEngine(
        bundledTemplateRoot: String,
        filesystemTemplate: java.nio.file.Path
    ): TemplateEngine = {
      val created = new ConfiguredTemplateEngine(bundledTemplateRoot)
      created.allowCaching = true
      created.allowReload = false
      created.escapeMarkup = false
      created.packagePrefix = ScalateTemplatePrecompiler.packagePrefix(bundledTemplateRoot)
      created.resourceLoader = new FilesystemClasspathHybridResourceLoader(
        getClass.getClassLoader,
        bundledTemplateRoot,
        contextBindingPreamble(bundledTemplateRoot, Some(bundledTemplateRoot)),
        filesystemTemplate
      )
      created
    }

    def contextBindingPreamble(normalizedTemplateRoot: String, templateRoot: Option[String]): String = {
      val _ = templateRoot
      baseContextBindingPreamble +
        readOptionalClasspathTemplate(commonPreambleClasspath(normalizedTemplateRoot)).getOrElse("") +
        readOptionalClasspathTemplate(namingPreambleClasspath(normalizedTemplateRoot)).getOrElse("")
    }

    def commonPreambleClasspath(templateRoot: String): String = {
      val languageId = templateRoot.stripPrefix("/").stripSuffix("/").split("/").headOption.getOrElse("")
      s"$languageId/src/common/fragments/preamble.ssp"
    }

    def namingPreambleClasspath(templateRoot: String): String = {
      val normalized = templateRoot.stripPrefix("/").stripSuffix("/")
      s"$normalized/fragments/naming/preamble.ssp"
    }

    def readOptionalClasspathTemplate(resourcePath: String): Option[String] =
      readClasspathTemplateOptional(ScalateTemplatePaths.normalizeResourcePath(resourcePath))

    def readClasspathTemplateOptional(resourcePath: String): Option[String] =
      Option(getClass.getResourceAsStream(ScalateTemplatePaths.normalizeResourcePath(resourcePath))).map { stream =>
        try
          scala.io.Source.fromInputStream(stream, "UTF-8").mkString
        finally
          stream.close()
      }

    def inferTemplateRoot(templateClasspath: String): String = {
      val normalized = ScalateTemplatePaths.normalizeTemplateRoot(templateClasspath)
      val segments   = normalized.split("/").toList
      segments match {
        case "templates" :: language :: "src" :: "db" :: _ =>
          s"templates/$language/src/db"
        case language :: "src" :: feature :: _             =>
          s"$language/src/$feature"
        case _ if segments.length >= 2                     =>
          segments.take(2).mkString("/")
        case _                                             =>
          normalized
      }
    }

    def readClasspathTemplate(resourcePath: String): String = {
      val stream =
        Option(getClass.getResourceAsStream(resourcePath)).getOrElse {
          throw new IllegalArgumentException(s"SSP template not found on classpath: $resourcePath")
        }
      try
        scala.io.Source.fromInputStream(stream, "UTF-8").mkString.stripTrailing()
      finally
        stream.close()
    }

    def toObjectMap(attributes: Map[String, Any]): Map[String, Object] =
      attributes.map { case (key, value) =>
        key -> (value match {
          case nested: Map[?, ?] @unchecked =>
            nested
              .asInstanceOf[Map[String, Any]]
              .map { case (nestedKey, nestedValue) => nestedKey -> nestedValue.asInstanceOf[Object] }
              .asInstanceOf[Object]
          case items: List[?] @unchecked    =>
            items.map(_.asInstanceOf[Object]).asInstanceOf[Object]
          case other                        =>
            other.asInstanceOf[Object]
        })
      }
  }
}
