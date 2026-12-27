import assert from "node:assert/strict";
import test from "node:test";

import { createApiClients } from "generated/example/warehouseApi/client/clientRegistry";
import {
  ClientResponseError,
  parseClientResponse,
} from "generated/example/warehouseApi/client/clientResponse";
import type { ClientOperationHttpBinding } from "generated/example/warehouseApi/client/operationBindings";
import { WarehouseApiClient } from "generated/example/warehouseApi/clients/warehouseClient";
import { dumpApiModel } from "generated/example/warehouseApi/modelValidation";

test("default and explicitly supplied browser fetch use the global receiver", async () => {
  const baseUrl = "https://example.test";
  const original = globalThis.fetch;
  const output = { shelfId: "one", sku: "w" };
  try {
    globalThis.fetch = async function (this: unknown) {
      assert.equal(this, globalThis);
      return Response.json(output, { status: 201 });
    };
    for (const client of [
      new WarehouseApiClient(baseUrl),
      createApiClients(baseUrl).warehouseClient,
      createApiClients(baseUrl, globalThis.fetch).warehouseClient,
    ]) {
      const result = await client.assignShelfSku(null, "one", "tenant", null, null, "w");
      assert.deepEqual(result, output);
    }
  } finally {
    globalThis.fetch = original;
  }
});

test("a custom fetch keeps its bound receiver", async () => {
  const transport = {
    output: { shelfId: "two", sku: "x" },
    async send() {
      return Response.json(this.output, { status: 201 });
    },
  };
  const { warehouseClient } = createApiClients("https://example.test", transport.send.bind(transport));
  const result = await warehouseClient.assignShelfSku(null, "two", "tenant", null, null, "x");
  assert.deepEqual(result, transport.output);
});

test("fetch encodes path labels and repeated queries and sends a primitive JSON payload", async () => {
  const { warehouseClient } = createApiClients("https://example.test//", async (url, init) => {
    assert.equal(
      url,
      "https://example.test/shelves/a%2Fb%21/skus?tenant=x%20y&preview=false&tag=%28one%29&tag=%26",
    );
    assert.equal(init?.method, "POST");
    assert.deepEqual(init.headers, {
      "X-Request-Id": "abc",
      "Content-Type": "application/json",
    });
    assert.equal(init.body, '"w"');
    return Response.json({ shelfId: "a/b!", sku: "w" }, { status: 201 });
  });

  const result = await warehouseClient.assignShelfSku("abc", "a/b!", "x y", false, ["(one)", "&"], "w");
  assert.deepEqual(result, { shelfId: "a/b!", sku: "w" });
});

test("fetch omits null fields from structured payloads and returns modeled conflicts", async () => {
  const item = {
    name: "Widget",
    package: { weightKg: 1, dimensions: { lengthCm: 2, widthCm: 3, heightCm: 4 } },
  };
  const { warehouseClient } = createApiClients("https://example.test", async (url, init) => {
    assert.equal(url, "https://example.test/warehouses/one/shelves/two/items");
    assert.deepEqual(init?.headers, { "content-type": "application/json" });
    assert.deepEqual(JSON.parse(String(init?.body)), item);
    return Response.json({ message: "conflict" }, { status: 409 });
  });

  const result = await warehouseClient.createShelfItem("application/json", null, "one", "two", {
    ...item,
    description: null,
  });
  assert.deepEqual(result, { message: "conflict" });
  assert.throws(() => dumpApiModel(null), TypeError);
});

test("response parsing reads headers without JSON and distinguishes empty success and error", async () => {
  const binding: ClientOperationHttpBinding = {
    variantsByStatus: { 200: "ShelfSkuOutput", 400: "__empty__" },
    variantsByTypeName: {
      ShelfSkuOutput: {
        statusCode: 200,
        mediaType: null,
        headerBindings: [["sku", "X-Sku"], ["shelfId", "X-Shelf-Id"]],
        staticHeaders: [],
      },
    },
  };
  const response = {
    status: 200,
    headers: { "x-sku": "w", "x-shelf-id": "one" },
    text: async () => "",
    json: async () => assert.fail("Unexpected JSON read for a bodyless response"),
  };

  assert.deepEqual(await parseClientResponse(response, binding), { sku: "w", shelfId: "one" });
  assert.equal(await parseClientResponse({ ...response, status: 204 }, binding), null);
  await assert.rejects(parseClientResponse({ ...response, status: 400 }, binding), ClientResponseError);
});
