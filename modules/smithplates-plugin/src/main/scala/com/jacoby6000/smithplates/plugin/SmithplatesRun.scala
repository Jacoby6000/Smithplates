package com.jacoby6000.smithplates.plugin

import software.amazon.smithy.build.FileManifest
import software.amazon.smithy.build.PluginContext
import software.amazon.smithy.model.Model
import software.amazon.smithy.model.node.Node

import java.io.InputStream
import java.nio.file.Files
import java.nio.file.Path
import java.util.logging.Level
import java.util.logging.Logger
import scala.util.control.NonFatal

/** Entry point for Smithy's `run::artifact` plugin. */
object SmithplatesRun {
  def main(args: Array[String]): Unit =
    try {
      val level   = Level.parse(sys.env.getOrElse("SMITHPLATES_LOG_LEVEL", "WARNING"))
      val root    = Logger.getLogger("")
      root.setLevel(level)
      root.getHandlers.foreach(_.setLevel(level))
      val project = Path.of(sys.env.getOrElse("SMITHY_ROOT_DIR", "."))
      internal.execute(args.toList, System.in, project, Path.of("").toAbsolutePath)
    } catch {
      case NonFatal(error) =>
        System.err.println(s"smithplates-run: ${error.getMessage}")
        sys.exit(1)
    }

  /** Internal implementation surface — not part of the stable API; subject to change without notice. */
  object internal {
    def execute(args: List[String], input: InputStream, project: Path, output: Path): Unit = {
      val path       = args match {
        case name :: Nil => project.resolve(name)
        case _           => throw new IllegalArgumentException("usage: smithplates-run SETTINGS.json")
      }
      val settings   = Node.parse(Files.readString(path), path.toString).expectObjectNode()
      val projection = Node.parse(input, "projection.json").expectObjectNode()
      val model      = Model.assembler().addDocumentNode(projection).assemble().unwrap()
      val manifest   = FileManifest.create(output)
      val context    = PluginContext.builder().model(model).settings(settings).fileManifest(manifest).build()
      new SmithplatesBuildPlugin().execute(context)
      if (manifest.getFiles.isEmpty) {
        throw new IllegalStateException("No files generated; check selected services and targets")
      }
    }
  }
}
