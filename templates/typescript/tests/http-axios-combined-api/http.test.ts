import assert from "node:assert/strict";
import test from "node:test";
import axios from "axios";

import { createApiClients } from "generated/example/warehouseApi/client/clientRegistry";

test("axios sends encoded labels, an idempotency header and a nested JSON payload", async () => {
  const item = {
    name: "Widget",
    package: { weightKg: 1, dimensions: { lengthCm: 2, widthCm: 3, heightCm: 4 } },
  };
  const http = axios.create({
    adapter: async (config) => {
      assert.equal(config.method, "post");
      assert.equal(config.url, "https://example.test/warehouses/one/shelves/2%20a/items");
      assert.equal(config.headers["X-Idempotency-Key"], "abc");
      assert.deepEqual(JSON.parse(config.data), item);
      return {
        config,
        status: 201,
        statusText: "Created",
        headers: {},
        data: { itemId: "1", name: "Widget" },
      };
    },
  });

  const { warehouseClient } = createApiClients("https://example.test///", http);
  const result = await warehouseClient.createShelfItem(null, "abc", "one", "2 a", {
    ...item,
    description: null,
  });
  assert.deepEqual(result, { itemId: "1", name: "Widget" });
});
