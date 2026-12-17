package com.jacoby6000.smithplates.http

import software.amazon.smithy.model.Model
import software.amazon.smithy.model.loader.ModelAssembler

import java.io.InputStream
import java.nio.charset.StandardCharsets

object HttpTestModelLoader {
  val HttpTraitsModelId: String     = "META-INF/smithy/smithplates.codegen.http.smithy"
  val ModelPolicyModelId: String    = "META-INF/smithy/smithplates.codegen.http.model-policies.smithy"
  val ClientBindingsModelId: String = "META-INF/smithy/smithplates.codegen.http.client-bindings.smithy"

  def assemblerWithHttpTraits: ModelAssembler = {
    val assembler = Model.assembler().disableValidation()
    assembler.addUnparsedModel(HttpTraitsModelId, internal.readClasspathResource(HttpTraitsModelId))
    assembler.addUnparsedModel(ModelPolicyModelId, internal.readClasspathResource(ModelPolicyModelId))
    assembler.addUnparsedModel(ClientBindingsModelId, internal.readClasspathResource(ClientBindingsModelId))
    assembler
  }

  def assemble(additionalModels: (String, String)*): Model = {
    val assembler = assemblerWithHttpTraits
    additionalModels.foreach { case (id, content) => assembler.addUnparsedModel(id, content) }
    assembler.assemble().unwrap()
  }

  /** Internal implementation surface — not part of the stable API; subject to change without notice. */
  object internal {
    def readClasspathResource(path: String): String = {
      val stream = Option(getClass.getClassLoader.getResourceAsStream(path)).getOrElse {
        throw new IllegalStateException(
          s"HTTP trait Smithy model not on classpath at '$path'. " +
            "Ensure smithplates-http-ir is on the classpath."
        )
      }
      try readStream(stream)
      finally stream.close()
    }
    def readStream(stream: InputStream): String     =
      new String(stream.readAllBytes(), StandardCharsets.UTF_8)
  }
}
