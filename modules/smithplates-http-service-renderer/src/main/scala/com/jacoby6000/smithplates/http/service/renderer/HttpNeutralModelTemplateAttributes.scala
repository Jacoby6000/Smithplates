package com.jacoby6000.smithplates.http.service.renderer

import com.jacoby6000.smithplates.codegen.core.AppliedTrait
import com.jacoby6000.smithplates.codegen.core.EnumValue
import com.jacoby6000.smithplates.codegen.core.Field
import com.jacoby6000.smithplates.codegen.core.Model
import com.jacoby6000.smithplates.codegen.core.ModelId
import com.jacoby6000.smithplates.codegen.core.ModelSet
import com.jacoby6000.smithplates.codegen.core.NeutralType
import com.jacoby6000.smithplates.codegen.core.NeutralType.*
import com.jacoby6000.smithplates.codegen.core.SmithyNodeValue.StringValue
import com.jacoby6000.smithplates.codegen.core.TimestampFormat
import com.jacoby6000.smithplates.codegen.core.TypeResolver
import com.jacoby6000.smithplates.codegen.core.planning.TemplateView
import com.jacoby6000.smithplates.codegen.core.strategy.Conventions
import com.jacoby6000.smithplates.codegen.core.strategy.RenderContext
import com.jacoby6000.smithplates.http.codegen.HttpErrorMeta
import com.jacoby6000.smithplates.http.codegen.HttpMeta

object HttpNeutralModelTemplateAttributes {
  type StructureView = TemplateView[Model.Structure[HttpMeta], HttpMeta]
  type UnionView     = TemplateView[Model.Union[HttpMeta], HttpMeta]
  type EnumView      = TemplateView[Model.EnumModel[HttpMeta], HttpMeta]
  type ModelView[S]  = TemplateView[S, HttpMeta]

  def structureFields(ctx: StructureView): List[Field] =
    ctx.subject.fields

  def problemError(ctx: StructureView): Option[HttpErrorMeta] =
    ctx.subject.meta.feature match {
      case HttpMeta.HttpResponseMeta(_, _, _, error) => error
      case _                                         => None
    }

  def extendsProblem(ctx: StructureView): Boolean =
    problemError(ctx).isDefined

  def httpProblemImportModule[S](ctx: ModelView[S]): String =
    HttpCodegenProblemBase.importModule(ctx)

  def httpProblemClassName: String =
    HttpCodegenProblemBase.ClassName

  def problemDefaultFields(ctx: StructureView): List[(String, String)] = {
    val fieldNames = structureFields(ctx).map(_.name).toSet
    problemError(ctx).toList.flatMap { error =>
      List(
        internal.defaultField("type", error.problemType, fieldNames),
        internal.defaultField("title", error.title, fieldNames),
        internal.defaultField("detail", error.defaultDetail, fieldNames)
      ).flatten
    }
  }

  def importModels[S](ctx: ModelView[S], subject: Model[HttpMeta]): List[Model[HttpMeta]] =
    ctx.usedTypes
      .filterNot(_.id == subject.id)
      .filterNot(_.asAlias.isDefined)
      .distinctBy(_.id)
      .sortBy(model => ctx.conventions.modulePath(model.id))

  def structureNeedsDatetimeImport(ctx: StructureView): Boolean =
    internal.needsDatetimeImport(ctx, structureFields(ctx).iterator.map(_.tpe))

  def unionNeedsDatetimeImport(ctx: UnionView): Boolean =
    internal.needsDatetimeImport(ctx, ctx.subject.members.iterator.map(_.tpe))

  def fieldName(@scala.annotation.unused ctx: StructureView, field: Field): String =
    field.name

  def fieldType(ctx: StructureView, field: Field): String =
    renderType(field.tpe, ctx)

  def valueType(field: Field): NeutralType = field.tpe match {
    case OptionalT(inner) => inner
    case other            => other
  }

  def fieldDefault(field: Field): String =
    if (isOptional(field.tpe)) {
      "default=None"
    } else {
      "..."
    }

  def className[S](ctx: ModelView[S]): String =
    internal.subjectModel(ctx).map(model => ctx.conventions.className(model.id)).getOrElse("")

  def enumValueName(@scala.annotation.unused ctx: EnumView, value: EnumValue): String =
    value.name

  def unionVariantTypeName(ctx: UnionView, memberName: String): String =
    s"${className(ctx)}${memberName.capitalize}"

  def unionTypeAlias(ctx: UnionView): String =
    ctx.subject.members.map(member => unionVariantTypeName(ctx, member.name)).mkString(" | ")

  def unionFieldName(@scala.annotation.unused ctx: UnionView, memberName: String): String =
    memberName

  def unionMemberType(ctx: UnionView, member: com.jacoby6000.smithplates.codegen.core.Variant): String =
    renderType(member.tpe, unionTargetView(ctx))

  def unionTargetView(ctx: UnionView): UnionView =
    targetView(ctx, ctx.subject.members.map(m => unionVariantTypeName(ctx, m.name)).toSet)

  def targetView[S <: Model[HttpMeta]](ctx: ModelView[S], locals: Set[String]): ModelView[S] = {
    val imports  = importModels(ctx, ctx.subject).map(m => m.id -> ctx.conventions.className(m.id))
    val occupied = locals + className(ctx)
    val reserved = occupied ++ imports.map(_._2)
    val aliases  = imports.foldLeft(Map.empty[ModelId, String]) { case (names, (id, name)) =>
      val used   = names.values.toSet
      val target =
        if (!occupied(name) && !used(name)) name
        else Iterator.iterate(name + "Shape")(_ + "Shape").find(n => !reserved(n) && !used(n)).get
      names.updated(id, target)
    }
    ctx.copy(conventions = new Conventions {
      export ctx.conventions.{className as _, *}
      def className(id: ModelId): String = aliases.getOrElse(id, ctx.conventions.className(id))
    })
  }

  def unionImportedTypeAlias(ctx: UnionView, model: Model[HttpMeta]): String =
    unionTargetView(ctx).conventions.className(model.id)

  def validateFunctionName(ctx: UnionView): String =
    s"validate_${ctx.conventions.memberName(ctx.subject.id.name).stripSuffix("_")}"

  def modulePath[S](ctx: ModelView[S], model: Model[HttpMeta]): String =
    ctx.conventions.modulePath(model.id)

  def renderType[S](tpe: NeutralType, ctx: ModelView[S]): String =
    ctx.typeRenderer.render(tpe, internal.renderContext(ctx))

  def isOptional(tpe: NeutralType): Boolean =
    tpe match {
      case OptionalT(_) => true
      case _            => false
    }

  /** Internal implementation surface — not part of the stable API; subject to change without notice. */
  object internal {
    def jsonMemberName(name: String, traits: List[AppliedTrait]): String =
      traits
        .collectFirst { case AppliedTrait(ModelId("smithy.api", "jsonName"), StringValue(value), _) =>
          value
        }
        .getOrElse(name)

    def jsonMemberNames(fields: List[Field]): Map[String, String] =
      fields.map(f => f.name -> jsonMemberName(f.name, f.traits)).toMap.withDefault(identity)

    def renderContext[S](ctx: ModelView[S]): RenderContext[HttpMeta] =
      RenderContext(typeResolver = resolver(ctx), conventions = ctx.conventions)

    def defaultField(
        name: String,
        value: Option[String],
        existingFieldNames: Set[String]
    ): Option[(String, String)] =
      value
        .filter(_ => !existingFieldNames.contains(name))
        .map(inner => name -> inner)

    def needsDatetimeImport[S](ctx: ModelView[S], types: Iterator[NeutralType]): Boolean = {
      val resolve = resolver(ctx)
      types.exists(containsType(_, TimestampT(TimestampFormat.DateTime), resolve))
    }

    def containsType(
        tpe: NeutralType,
        target: NeutralType,
        resolver: TypeResolver[HttpMeta],
        nested: Boolean = false): Boolean = {
      lazy val visited                         = scala.collection.mutable.Set.empty[ModelId]
      def visit(current: NeutralType): Boolean = resolver.underlying(current) match {
        case OptionalT(inner)                                                => visit(inner)
        case ListT(element)                                                  => visit(element)
        case MapT(key, value)                                                => visit(key) || visit(value)
        case ref: ModelRef if nested && ref != target && visited.add(ref.id) =>
          resolver.resolve(ref).exists { model =>
            model.asStructure.exists(_.fields.exists(f => visit(f.tpe))) ||
            model.asUnion.exists(_.members.exists(m => visit(m.tpe)))
          }
        case other                                                           => other == target
      }
      visit(tpe)
    }

    def resolver[S](ctx: ModelView[S]): TypeResolver[HttpMeta] =
      TypeResolver.fromModelSet(ModelSet(subjectModel(ctx).toList ++ ctx.usedTypes))

    def subjectModel[S](ctx: ModelView[S]): Option[Model[HttpMeta]] =
      ctx.subject match {
        case model: Model[?] => Some(model.asInstanceOf[Model[HttpMeta]])
        case _               => None
      }
  }
}
