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
        |structure Details { @jsonName("detail-text") text: String }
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
        |structure Note { text: String, count: Integer }
        |apply Note @modelPolicy(strictTypes: false, unknownFields: "ignore")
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

  test("request coercion and unknown-field policies apply only to the annotated model") {
    val files = sources(defaultFastApiSettings())
    assert(files("note.py").contains("""class Note(BaseModel, extra="ignore"):"""))
    assert(!files("note.py").contains("strict=True"))
    assert(files("units.py").contains("class _SmithplatesRequest(Units, defer_build=True):"))
  }

  test("signed request extras follow the effective policy at each depth") {
    val client = sources(clientSettings("python", "httpx"))
    assert(client("details.py").contains("""class Details(AliasPresence, extra="allow"):"""))
    assert(client("bindings.py").contains("class AliasPresence"))
    assert(!client("details.py").contains("request_validation"))
    val files  = sources(defaultFastApiSettings())
    assert(files("details.py").contains(".SignedExtras, defer_build=True"))
    assert(!files("note.py").contains(".SignedExtras"))
    assert(!files("envelope.py").contains(".SignedExtras"))
  }
}
