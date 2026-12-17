package com.jacoby6000.smithplates.http.service.renderer

import cats.syntax.all.*
import com.jacoby6000.smithplates.codegen.core.ModelId
import com.jacoby6000.smithplates.codegen.core.OperationModel
import com.jacoby6000.smithplates.codegen.core.ServiceModel
import com.jacoby6000.smithplates.http.HttpValidated
import com.jacoby6000.smithplates.http.codegen.HttpInputMemberBindingMeta
import com.jacoby6000.smithplates.http.codegen.HttpOperationBodyBindingMeta
import com.jacoby6000.smithplates.http.codegen.HttpOperationMeta
import com.jacoby6000.smithplates.http.codegen.HttpServiceMeta
import com.jacoby6000.smithplates.http.model.InvalidHttpService
import com.jacoby6000.smithplates.smithy.neutral.ModelIds
import software.amazon.smithy.model.Model
import software.amazon.smithy.model.neighbor.RelationshipType
import software.amazon.smithy.model.neighbor.Walker
import software.amazon.smithy.model.shapes.MemberShape
import software.amazon.smithy.model.shapes.Shape
import software.amazon.smithy.model.shapes.ShapeId
import software.amazon.smithy.model.traits.HttpPayloadTrait
import software.amazon.smithy.model.traits.JsonNameTrait
import software.amazon.smithy.model.traits.LengthTrait
import software.amazon.smithy.model.traits.NestedPropertiesTrait

import scala.jdk.CollectionConverters.*
import scala.jdk.OptionConverters.*

/** Per-operation checks from original Smithy members, before list targets are inlined. */
object RustRequestLengths {
  enum Step {
    case Field(wireName: String)
    case Element
  }

  enum Kind {
    case String, List
  }

  final case class Check(member: ShapeId, path: List[Step], kind: Kind, min: Option[Long], max: Option[Long])

  type Plans = Map[ModelId, List[Check]]

  def plan(
      model: Model,
      services: List[ServiceModel[HttpServiceMeta, HttpOperationMeta]],
      bundledArtifacts: Boolean): HttpValidated[Plans] = {
    val walker                            = new Walker(model)
    def closure(shape: Shape): Set[Shape] =
      walker.walkShapes(shape, _.getRelationshipType != RelationshipType.MIXIN).asScala.toSet

    services
      .traverse { service =>
        val serviceShape = model.expectShape(ModelIds.toShapeId(service.id))
        val constrained  = closure(serviceShape).filter(_.hasTrait(LengthTrait.ID)).map(_.getId)
        if (constrained.isEmpty) {
          Map.empty[ModelId, List[Check]].validNel
        } else {
          val scans       = service.operations.map(op => op.id -> internal.scan(model, op))
          val covered     = scans
            .flatMap(_._2.collect { case internal.Checked(check, target) => List(check.member, target) })
            .flatten
            .toSet
          val responseIds = service.meta.feature.serviceErrors.map(_.id) ++ service.operations.flatMap { op =>
            op.output.toList.map(_.id) ++ op.errors.map(_.id) ++ op.meta.feature.responseVariants.flatMap(
              _.modelShapeId)
          }
          val blocked     = (responseIds.distinct.map(id => model.expectShape(ModelIds.toShapeId(id))) ++
            scans.flatMap(_._2.collect { case internal.Blocked(shape) => shape })).flatMap(closure).map(_.getId).toSet
          val unsupported =
            if (bundledArtifacts) constrained.diff(covered) ++ constrained.intersect(blocked)
            else constrained
          unsupported.toList
            .sortBy(_.toString)
            .traverse_ { id =>
              InvalidHttpService(
                id,
                "bundled Rust client: unsupported @smithy.api#length; only bundled JSON request strings and lists are supported"
              ).invalidNel[Unit]
            }
            .as(scans.map { case (id, visits) =>
              id -> visits.collect { case internal.Checked(check, _) => check }
            }.toMap)
        }
      }
      .map(_.foldLeft(Map.empty[ModelId, List[Check]])(_ ++ _))
  }

  /** Internal implementation surface — not part of the stable API; subject to change without notice. */
  object internal {
    sealed trait Visit
    final case class Checked(check: Check, target: ShapeId) extends Visit
    final case class Blocked(shape: Shape)                  extends Visit

    def wireName(member: MemberShape): String =
      member.getTrait(classOf[JsonNameTrait]).toScala.fold(member.getMemberName)(_.getValue)

    def scan(model: Model, op: OperationModel[HttpOperationMeta]): List[Visit] = {
      def fields(members: List[MemberShape], path: List[Step], include: MemberShape => Boolean): List[Visit] = {
        val ambiguous =
          members.groupBy(wireName).collect { case (name, duplicates) if duplicates.size > 1 => name }.toSet
        members.flatMap { member =>
          val name = wireName(member)
          if (include(member) && !ambiguous(name)) visit(member, path :+ Step.Field(name))
          else List(Blocked(member))
        }
      }

      def visit(member: MemberShape, path: List[Step]): List[Visit] = {
        val target = model.expectShape(member.getTarget)
        val kind   =
          if (target.isStringShape) Some(Kind.String)
          else if (target.isListShape) Some(Kind.List)
          else None
        val checks = for {
          k      <- kind.toList
          length <- member.getMemberTrait(model, classOf[LengthTrait]).toScala.toList
          min     = length.getMin.toScala.map(_.longValue)
          max     = length.getMax.toScala.map(_.longValue)
        } yield Checked(Check(member.getId, path, k, min, max), target.getId)
        val nested =
          if (target.isStructureShape) {
            fields(target.members().asScala.toList, path, _ => true)
          } else if (target.isListShape) {
            visit(target.asListShape.get().getMember, path :+ Step.Element)
          } else if (!target.isStringShape) {
            List(Blocked(member))
          } else Nil
        // Structures can be traversed, but a constraint on the structure itself is unsupported.
        checks ++ nested
      }

      op.input.toList.flatMap { ref =>
        val input   = model.expectShape(ModelIds.toShapeId(ref.id))
        val meta    = op.meta.feature
        val members = input.members().asScala.toList
        val payload = members.find(member =>
          member.hasTrait(classOf[HttpPayloadTrait]) && member.hasTrait(classOf[NestedPropertiesTrait]))
        val bound   = meta.inputMembers.filter(_.binding != HttpInputMemberBindingMeta.Payload).map(_.name).toSet
        fields(
          members,
          Nil,
          member =>
            payload
              .fold(meta.bodyBinding != HttpOperationBodyBindingMeta.None && !bound(member.getMemberName))(_ == member))
      }
    }
  }
}
