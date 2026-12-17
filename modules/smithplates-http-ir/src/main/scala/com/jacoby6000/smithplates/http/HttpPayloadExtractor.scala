package com.jacoby6000.smithplates.http

import cats.syntax.all.*
import com.jacoby6000.smithplates.http.SmithyHttpTraitAccess.*
import com.jacoby6000.smithplates.http.codegen.HttpBlobMeta
import com.jacoby6000.smithplates.http.model.*
import software.amazon.smithy.model.Model
import software.amazon.smithy.model.shapes.MemberShape
import software.amazon.smithy.model.shapes.ShapeId
import software.amazon.smithy.model.traits.HttpPayloadTrait
import software.amazon.smithy.model.traits.MediaTypeTrait
import software.amazon.smithy.model.traits.StreamingTrait

import scala.jdk.CollectionConverters.*
import scala.jdk.OptionConverters.*

private[http] object HttpPayloadExtractor {
  val SignedById: ShapeId = ShapeId.from("smithplates.codegen.http#signedBy")

  def payload(model: Model, container: ShapeId): Option[MemberShape] =
    model
      .getShape(container)
      .toScala
      .flatMap(_.getAllMembers.values.asScala.find(_.hasTrait(classOf[HttpPayloadTrait])))

  def signatureMember(member: MemberShape): Option[String] =
    member.findTrait(SignedById).toScala.flatMap(_.toNode.asStringNode.toScala).map(_.getValue)

  def blob(model: Model, member: MemberShape): Option[HttpBlobMeta] =
    model.getShape(member.getTarget).toScala.filter(_.isBlobShape).map { target =>
      HttpBlobMeta(
        mediaType =
          target.getTrait(classOf[MediaTypeTrait]).toScala.map(_.getValue).getOrElse("application/octet-stream"),
        streaming = target.hasTrait(classOf[StreamingTrait])
      )
    }

  def validateSignatures(model: Model, services: List[HttpService]): HttpValidated[Unit] = {
    val operations = services.flatMap(_.routeGroups.flatMap(_.operations))
    val inputs     = operations.filterNot(_.websocket).map(_.inputShape).toSet
    val excluded   = operations.flatMap(_.outputShape).toSet ++ operations.filter(_.websocket).map(_.inputShape) ++
      operations.flatMap(_.operationErrors.map(_.shapeId)) ++ services.flatMap(_.serviceErrors.map(_.shapeId))
    model.getShapesWithTrait(SignedById).asScala.toList.sortBy(_.getId.toString).traverse_ { shape =>
      shape.asMemberShape.toScala match {
        case Some(member) if inputs(member.getContainer) && !excluded(member.getContainer) =>
          internal.validateSignature(model, member)
        case _                                                                             =>
          InvalidSignedPayload(
            shape.getId,
            "only supported on HTTP input payloads, not outputs or WebSockets").invalidNel
      }
    }
  }

  /** Internal implementation surface — not part of the stable API; subject to change without notice. */
  object internal {
    def validateSignature(model: Model, member: MemberShape): HttpValidated[Unit] = {
      def invalid(reason: String): HttpValidated[Unit] = InvalidSignedPayload(member.getId, reason).invalidNel

      val siblings                            = model.expectShape(member.getContainer).getAllMembers.asScala
      def binding(field: MemberShape)         = HttpOperationInputMemberExtractor.internal.resolveBinding(field)
      def isBody(field: MemberShape): Boolean = binding(field) == HttpInputMemberBinding.Payload()

      if (!member.hasTrait(classOf[HttpPayloadTrait]) || !member.requiredMember || !isBody(member)) {
        invalid("requires a required @httpPayload member")
      } else if (model.expectShape(member.getTarget).hasTrait(classOf[StreamingTrait])) {
        invalid("streaming payloads cannot be signed")
      } else {
        val name = signatureMember(member).getOrElse("")
        siblings.get(name) match {
          case None                                         => invalid(s"unknown signature member '$name'")
          case Some(signature) if signature == member       => invalid("a payload cannot sign itself")
          case Some(signature) if !signature.requiredMember =>
            invalid(s"signature member '$name' must be required")
          case Some(signature)                              =>
            binding(signature) match {
              case HttpInputMemberBinding.Payload()                                           =>
                invalid(s"signature member '$name' must use @httpHeader, @httpQuery, or @httpLabel")
              case HttpInputMemberBinding.Header(key) if key.equalsIgnoreCase("Content-Type") =>
                invalid(s"signature member '$name' cannot use the payload Content-Type header")
              case _ if siblings.values.count(isBody) != 1                                    =>
                invalid("the signed payload must be the only body member")
              case _                                                                          =>
                val target = model.expectShape(signature.getTarget)
                if (!target.isStringShape || target.isEnumShape)
                  invalid(s"signature member '$name' must target a string")
                else ().validNel
            }
        }
      }
    }
  }
}
