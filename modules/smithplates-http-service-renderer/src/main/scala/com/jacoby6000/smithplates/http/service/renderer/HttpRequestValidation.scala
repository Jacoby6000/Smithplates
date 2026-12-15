package com.jacoby6000.smithplates.http.service.renderer

import com.jacoby6000.smithplates.codegen.core.ModelId
import com.jacoby6000.smithplates.codegen.core.SmithyNodeValue
import com.jacoby6000.smithplates.smithy.neutral.ModelIds
import com.jacoby6000.smithplates.smithy.neutral.SmithyAppliedTraits
import software.amazon.smithy.model.Model
import software.amazon.smithy.model.shapes.MemberShape

import scala.jdk.CollectionConverters.*

final case class RequestValidationSettings(strict: Boolean = false, extra: String = "ignore")

/** Keep constraints at their original depth even when a collection is rendered inline. */
final case class InputRules(
    target: ModelId,
    traits: Map[String, SmithyNodeValue],
    children: List[InputRules]
) {
  def constrained: Boolean                   = traits.nonEmpty || children.exists(_.constrained)
  def references(ids: Set[ModelId]): Boolean = ids(target) || children.exists(_.references(ids))
}

final case class HttpRequestValidation(
    settings: RequestValidationSettings,
    fields: Map[ModelId, Map[String, InputRules]],
    requestModels: Set[ModelId]
) {
  def rules(id: ModelId, name: String): Option[InputRules] = fields.get(id).flatMap(_.get(name))
}

object HttpRequestValidation {
  val empty: HttpRequestValidation = HttpRequestValidation(RequestValidationSettings(), Map.empty, Set.empty)

  def apply(model: Model, inputs: Set[ModelId], settings: RequestValidationSettings): HttpRequestValidation = {
    def rules(member: MemberShape): InputRules = {
      val target   = model.expectShape(member.getTarget)
      val traits   = (SmithyAppliedTraits.fromShape(target) ++ SmithyAppliedTraits.fromShape(member)).collect {
        case t if t.id.namespace == "smithy.api" && internal.constraints(t.id.name) => t.id.name -> t.value
      }.toMap
      val children =
        if (target.isListShape) List(rules(target.asListShape.get().getMember))
        else if (target.isMapShape) {
          val map = target.asMapShape.get()
          List(rules(map.getKey), rules(map.getValue))
        } else Nil
      InputRules(ModelIds.fromShapeId(target.getId), traits, children)
    }

    // Only follow request edges. A shape shared with an output keeps its unconstrained base class.
    val fields                                   = scala.collection.mutable.Map.empty[ModelId, Map[String, InputRules]]
    def visit(id: ModelId): Unit                 = {
      val shape = model.expectShape(ModelIds.toShapeId(id))
      if (!fields.contains(id) && (shape.isStructureShape || shape.isUnionShape)) {
        val members = shape.getAllMembers.asScala.toMap.view.mapValues(rules).toMap
        fields.update(id, members)
        members.values.foreach(visitMember)
      }
    }
    def visitMember(member: InputRules): Unit    = {
      visit(member.target)
      member.children.foreach(visitMember)
    }
    inputs.foreach(visit)
    val direct                                   = fields.iterator.collect {
      case (id, members) if settings.strict || settings.extra != "ignore" || members.values.exists(_.constrained) => id
    }.toSet
    @scala.annotation.tailrec
    def parents(ids: Set[ModelId]): Set[ModelId] = {
      val next = ids ++ fields.iterator.collect {
        case (id, members) if members.values.exists(_.references(ids)) => id
      }
      if (next == ids) ids else parents(next)
    }
    HttpRequestValidation(settings, fields.toMap, parents(direct))
  }

  object internal {
    val constraints: Set[String] = Set("length", "range", "pattern", "uniqueItems")
  }
}
