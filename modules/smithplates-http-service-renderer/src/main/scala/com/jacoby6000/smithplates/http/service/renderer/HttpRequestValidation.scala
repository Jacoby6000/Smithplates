package com.jacoby6000.smithplates.http.service.renderer

import com.jacoby6000.smithplates.codegen.core.AppliedTrait
import com.jacoby6000.smithplates.codegen.core.Field
import com.jacoby6000.smithplates.codegen.core.ModelId
import com.jacoby6000.smithplates.codegen.core.ModelSet
import com.jacoby6000.smithplates.codegen.core.OperationModel
import com.jacoby6000.smithplates.codegen.core.SmithyNodeValue
import com.jacoby6000.smithplates.codegen.core.TypeResolver
import com.jacoby6000.smithplates.http.codegen.HttpMeta
import com.jacoby6000.smithplates.http.codegen.HttpOperationBodyBindingMeta
import com.jacoby6000.smithplates.http.codegen.HttpOperationMeta
import com.jacoby6000.smithplates.smithy.neutral.ModelIds
import com.jacoby6000.smithplates.smithy.neutral.SmithyAppliedTraits
import software.amazon.smithy.model.Model
import software.amazon.smithy.model.shapes.MemberShape
import software.amazon.smithy.model.shapes.ShapeType

import scala.jdk.CollectionConverters.*

/** Keep constraints at their original depth even when a collection is rendered inline. */
final case class InputRules(
    target: ModelId,
    traits: Map[String, SmithyNodeValue],
    strict: Boolean,
    children: List[InputRules],
    finiteNumbers: Boolean = false
) {
  def constrained: Boolean        = finiteNumbers || strict || traits.nonEmpty || children.exists(_.constrained)
  lazy val targets: List[ModelId] = if (children.isEmpty) List(target) else children.flatMap(_.targets)
}

final case class HttpRequestValidation(
    models: ModelSet[HttpMeta],
    fields: Map[ModelId, Map[String, InputRules]],
    requestModels: Set[ModelId],
    signedExtras: Set[ModelId] = Set.empty,
    extras: Map[ModelId, String] = Map.empty
) {
  def rules(id: ModelId, name: String): Option[InputRules] = fields.get(id).flatMap(_.get(name))
  val resolver: TypeResolver[HttpMeta]                     = TypeResolver.fromModelSet(models)

  def explicitInputExtra(op: OperationModel[HttpOperationMeta]): Option[String] =
    op.input.flatMap(ref => extras.get(ref.id))

  def inputExtra(op: OperationModel[HttpOperationMeta]): String = explicitInputExtra(op).getOrElse("ignore")

  def inputField(op: OperationModel[HttpOperationMeta], name: String): Option[(Field, InputRules)] =
    for {
      ref         <- op.input
      constraints <- rules(ref.id, name)
      structure   <- models.resolve(ref).flatMap(_.asStructure)
      field       <- structure.fields.find(_.name == name)
    } yield (field, constraints)
}

object HttpRequestValidation {
  def modelPolicy(traits: List[AppliedTrait]): Map[String, SmithyNodeValue] =
    traits
      .collectFirst {
        case AppliedTrait(
              ModelId("smithplates.codegen.http", "modelPolicy"),
              SmithyNodeValue.ObjectValue(members),
              _) =>
          members.toMap
      }
      .getOrElse(Map.empty)

  def unknownFields(policy: Map[String, SmithyNodeValue]): Option[String] =
    policy.get("unknownFields").collect { case SmithyNodeValue.StringValue(value) => value }

  val empty: HttpRequestValidation =
    HttpRequestValidation(ModelSet(Nil), Map.empty, Set.empty)

  def apply(
      model: Model,
      models: ModelSet[HttpMeta],
      operations: List[OperationModel[HttpOperationMeta]]): HttpRequestValidation = {
    def rules(signed: Boolean, strictTypes: Boolean)(member: MemberShape): InputRules = {
      val target   = model.expectShape(member.getTarget)
      val traits   = (SmithyAppliedTraits.fromShape(target) ++ SmithyAppliedTraits.fromShape(member)).collect {
        case t if t.id.namespace == "smithy.api" && internal.constraints(t.id.name) => t.id.name -> t.value
      }.toMap
      val children =
        if (target.isListShape) List(rules(signed, strictTypes)(target.asListShape.get().getMember))
        else if (target.isMapShape) {
          val map = target.asMapShape.get()
          List(rules(signed, strictTypes)(map.getKey), rules(signed, strictTypes)(map.getValue))
        } else Nil
      val strict   = strictTypes && internal.coercible(target.getType)
      val finite   = signed && (target.isDocumentShape || target.isFloatShape || target.isDoubleShape)
      InputRules(ModelIds.fromShapeId(target.getId), traits, strict, children, finite)
    }

    // Flattened inputs need binding rules, but only documents and nested objects need Python subclasses.
    val fields = scala.collection.mutable.Map.empty[ModelId, Map[String, InputRules]]
    val extras = scala.collection.mutable.Map.empty[ModelId, String]

    def visit(signed: Boolean)(id: ModelId): Unit = {
      val shape = model.expectShape(ModelIds.toShapeId(id))
      if (!fields.contains(id) && (shape.isStructureShape || shape.isUnionShape)) {
        val policy  = models.resolve(id).fold(Map.empty[String, SmithyNodeValue])(m => modelPolicy(m.meta.traits))
        unknownFields(policy).foreach(extras.update(id, _))
        val strict  = !policy.get("strictTypes").contains(SmithyNodeValue.BooleanValue(false))
        val members = shape.getAllMembers.asScala.toMap.view.mapValues(rules(signed, strict)).toMap
        fields.update(id, members)
        members.valuesIterator.flatMap(_.targets).foreach(visit(signed))
      }
    }

    // Visit signed inputs first so shared request models retain their numeric checks.
    val inputs       = operations.flatMap(_.input).distinct
    operations
      .filter(_.meta.feature.signatureMember.isDefined)
      .flatMap(_.input)
      .distinct
      .foreach(ref => visit(true)(ref.id))
    val signedExtras = extras.iterator.collect { case (id, "allow") => id }.toSet
    inputs.foreach(ref => visit(false)(ref.id))
    val documents    = operations
      .filter(_.meta.feature.bodyBinding.isInstanceOf[HttpOperationBodyBindingMeta.Document])
      .flatMap(_.input.map(_.id))
      .toSet
    val nested       = fields.valuesIterator.flatMap(_.valuesIterator).flatMap(_.targets).toSet

    @scala.annotation.tailrec
    def parents(ids: Set[ModelId]): Set[ModelId] = {
      val next = ids ++ fields.iterator.collect {
        case (id, members) if members.valuesIterator.flatMap(_.targets).exists(ids) => id
      }
      if (next == ids) ids else parents(next)
    }

    val required = parents(signedExtras ++ fields.iterator.collect {
      case (id, members) if members.values.exists(_.constrained) => id
    })
    HttpRequestValidation(models, fields.toMap, required.intersect(documents ++ nested), signedExtras, extras.toMap)
  }

  object internal {
    // JSON strings already reject non-strings. Only these primitives need coercion disabled.
    val coercible: Set[ShapeType] = {
      import ShapeType.*
      Set(BOOLEAN, BYTE, SHORT, INTEGER, INT_ENUM, LONG, BIG_INTEGER, FLOAT, DOUBLE)
    }
    val constraints: Set[String]  = Set("length", "range", "pattern", "uniqueItems")
  }
}
