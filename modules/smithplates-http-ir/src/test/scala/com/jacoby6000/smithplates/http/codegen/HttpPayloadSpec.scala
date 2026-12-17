package com.jacoby6000.smithplates.http.codegen

import com.jacoby6000.smithplates.codegen.core.ModelId
import com.jacoby6000.smithplates.codegen.core.NeutralType.BytesT
import com.jacoby6000.smithplates.http.HttpTestModelLoader
import munit.FunSuite

class HttpPayloadSpec extends FunSuite {
  def extract(input: String, output: String = "", uri: String = "/send") =
    HttpCoreModelExtractor.extract(
      HttpTestModelLoader.assemble(
        "payload.smithy" -> s"""$$version: "2"
          |namespace example
          |use smithplates.codegen.http#httpService
          |use smithplates.codegen.http#signedBy
          |@httpService service Api { version: "1", operations: [Send] }
          |@tags(["files"]) @http(method: "POST", uri: "$uri", code: 200)
          |operation Send { input: Request, output: Response }
          |structure Request { $input }
          |structure Response { $output }
          |structure Message { text: String }
          |string Signature
          |@mediaType("image/png") blob Image
          |@streaming blob Stream
          |""".stripMargin
      )
    )

  test("explicit payload-only blobs preserve media, streaming, response identity and alias resolution") {
    List(
      ("Blob", "smithy.api", HttpBlobMeta("application/octet-stream", false)),
      ("Image", "example", HttpBlobMeta("image/png", false)),
      ("Stream", "example", HttpBlobMeta("application/octet-stream", true))
    ).foreach { case (target, namespace, blob) =>
      val payload            = s"@required @httpPayload data: $target"
      val (models, services) = extract(payload, payload).fold(errors => fail(errors.toString), identity)
      val op                 = services.head.operations.head.meta.feature
      assertEquals(op.requestBlob, Some(blob))
      assertEquals(op.responseBlob, Some(blob))
      assertEquals(op.bodyBinding, HttpOperationBodyBindingMeta.Members(op.inputMembers))
      val variant            = op.responseVariants.head
      assertEquals(variant.modelShapeId, Some(ModelId(namespace, target)))
      assertEquals(variant.mediaType, Some(blob.mediaType))
      assertEquals(variant.variantTypeName, "Blob")
      if (namespace == "example") {
        assert(models.aliases.exists(alias => alias.id.name == target && alias.underlying == BytesT))
      }
    }
  }

  test("document fields targeting blobs keep JSON bindings") {
    val (_, services) = extract("data: Image", "data: Blob").fold(errors => fail(errors.toString), identity)
    val op            = services.head.operations.head.meta.feature
    assertEquals(op.requestBlob, None)
    assertEquals(op.responseBlob, None)
    assertEquals(op.bodyBinding, HttpOperationBodyBindingMeta.Document("Request"))
    assertEquals(op.responseVariants.head.mediaType, Some("application/json"))
  }

  val signed = """@required @httpPayload @signedBy("proofValue") data: Message"""
  val header = """@required @httpHeader("X-Proof") proofValue: Signature"""

  test("signed JSON and blob requests use the raw signature member name for every non-body binding") {
    List(
      (header, "/send", "Message"),
      ("""@required @httpQuery("proof") proofValue: String""", "/send", "Image"),
      ("@required @httpLabel proofValue: Signature", "/send/{proofValue}", "Blob")
    ).foreach { case (signature, uri, target) =>
      val input         = signature + ", " + signed.replace("Message", target)
      val (_, services) = extract(input, uri = uri).fold(errors => fail(errors.toString), identity)
      val op            = services.head.operations.head.meta.feature
      assertEquals(op.signatureMember, Some("proofValue"))
      assertEquals(op.requestBlob.isDefined, target != "Message")
      assertEquals(op.bodyBinding, HttpOperationBodyBindingMeta.Members(op.inputMembers.filter(_.name == "data")))
    }
  }

  test("invalid signed payloads report the affected member and reason") {
    List(
      (signed, "", "unknown signature"),
      (signed.replace("proofValue", "data"), "", "itself"),
      (signed + ", " + header.replace("@required", ""), "", "must be required"),
      (signed + ", " + header.replace("Signature", "Integer"), "", "string"),
      (signed + ", " + header.replace("X-Proof", "Content-Type"), "", "Content-Type"),
      (signed.replace("Message", "Blob") + ", " + header.replace("X-Proof", "cOnTeNt-TyPe"), "", "Content-Type"),
      (signed + ", @required proofValue: String", "", "@httpHeader"),
      (signed.replace("@required", "") + ", " + header, "", "required @httpPayload"),
      (signed.replace("@httpPayload", "") + ", " + header, "", "required @httpPayload"),
      (signed.replace("Message", "Stream") + ", " + header, "", "streaming"),
      ("", signed + ", " + header, "outputs")
    ).foreach { case (input, output, reason) =>
      val message = extract(input, output).fold(_.toList.map(_.message).mkString("; "), _ => fail(reason))
      assert(message.contains("@signedBy") && message.contains("$data") && message.contains(reason), message)
    }
  }
}
