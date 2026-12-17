package com.jacoby6000.smithplates.http.service.renderer

import com.jacoby6000.smithplates.http.HttpTestModelLoader
import com.jacoby6000.smithplates.http.service.renderer.HttpServiceCodegenRendererSpec.internal.*
import munit.FunSuite

class PythonModelPolicySpec extends FunSuite {
  val model = HttpTestModelLoader.assemble(
    "policies.smithy" ->
      """$version: "2"
        |namespace example
        |use smithplates.codegen.http#httpService
        |use smithplates.codegen.http#modelPolicy
        |use smithplates.codegen.http#explicitNull
        |
        |use smithplates.codegen.http#signedBy
        |@httpService service Catalog { version: "1", operations: [Write, Sign] }
        |@tags(["write"]) @http(method: "POST", uri: "/signed")
        |operation Sign {
        |    input := {
        |        @required @httpHeader("Proof") proof: String
        |        @required @httpPayload @signedBy("proof") body: Envelope
        |    }
        |}
        |structure Envelope { amount: BigDecimal, details: Details, note: Note }
        |@modelPolicy(unknownFields: "allow")
        |structure Details { text: String }
        |@tags(["write"]) @http(method: "POST", uri: "/items")
        |operation Write { input: Put }
        |structure Put { item: Item, price: Price, units: Units, note: Note }
        |
        |@modelPolicy(unknownFields: "forbid", finiteNumbers: true, strictTypes: true)
        |structure Item {
        |    @explicitNull @jsonName("item-count") count: Integer
        |    @required @explicitNull label: String
        |    description: String
        |}
        |@modelPolicy(finiteNumbers: true)
        |structure Price { amount: Double }
        |@modelPolicy(strictTypes: true)
        |structure Units { quantity: Integer }
        |structure Note { text: String }
        |apply Note @modelPolicy(unknownFields: "ignore")
        |""".stripMargin)

  def sources(settings: HttpServiceCodegenSettings): Map[String, String] =
    HttpServiceCodegenRenderer
      .render(model, settings)
      .fold(errors => fail(errors.toString), _.map(file => file.relativePath.split('/').last -> file.content).toMap)

  test("Python models distinguish nullable keys from omitted fields and preserve aliases on request overrides") {
    val server = sources(defaultFastApiSettings())
    val client = sources(clientSettings("python", "httpx"))
    List(server, client).foreach { files =>
      val item = files("item.py")
      assert(item.contains("""class Item(BaseModel, strict=True, allow_inf_nan=False, extra="forbid"):"""))
      assert(item.contains("""count: int | None = Field(..., alias="item-count")"""))
      assert(item.contains("label: str | None = Field(...)"))
      assert(item.contains("description: str | None = Field(default=None)"))
      assert(files("price.py").contains("class Price(BaseModel, allow_inf_nan=False):"))
      assert(files("units.py").contains("class Units(BaseModel, strict=True):"))
      assert(files("put.py").contains("class Put(BaseModel):"))
    }
    val item   = server("item.py")
    assert(item.contains("class _SmithplatesRequest(Item, defer_build=True):"))
    assert(item.contains("""count: Annotated[int, Field(strict=True)] | None = Field(..., alias="item-count")"""))
  }

  test("explicit unknown-field policies override server settings only on the annotated structure") {
    val settings = defaultFastApiSettings().copy(validation = RequestValidationSettings(extra = "allow"))
    val files    = sources(settings)
    assert(files("note.py").contains("""class Note(BaseModel, extra="ignore"):"""))
    assert(files("note.py").contains("class _SmithplatesRequest(Note, defer_build=True):"))
    assert(files("units.py").contains("""class _SmithplatesRequest(Units, extra="allow", defer_build=True):"""))
  }

  test("signed request extras follow the effective policy at each depth") {
    List("ignore", "allow", "forbid").foreach { extra =>
      val files =
        sources(defaultFastApiSettings().copy(validation = RequestValidationSettings(strict = false, extra = extra)))
      assert(files("details.py").contains(".SignedExtras, defer_build=True"))
      assert(!files("note.py").contains(".SignedExtras"))
      assertEquals(files("envelope.py").contains(".SignedExtras"), extra == "allow")
    }
  }
}
