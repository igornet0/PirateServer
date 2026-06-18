import { describe, expect, it } from "vitest";
import {
  isHeuristic8080ControlApiBase,
  resolveControlApiPrefill,
  suggestControlApiFromGrpcUrl,
} from "./controlApiUrl";

describe("suggestControlApiFromGrpcUrl", () => {
  it("maps LAN http gRPC :50051 to control-api :8080", () => {
    expect(suggestControlApiFromGrpcUrl("http://192.168.1.1:50051")).toBe("http://192.168.1.1:8080");
  });

  it("maps public http gRPC :50051 to https host without :8080", () => {
    expect(suggestControlApiFromGrpcUrl("http://host:50051")).toBe("https://host");
    expect(suggestControlApiFromGrpcUrl("http://shop.tgcryptomarket.ru:50051")).toBe(
      "https://shop.tgcryptomarket.ru",
    );
  });

  it("maps https gRPC :50051 to nginx host without :8080", () => {
    expect(suggestControlApiFromGrpcUrl("https://shop.example:50051")).toBe("https://shop.example");
    expect(suggestControlApiFromGrpcUrl("https://shop.tgcryptomarket.ru:50051")).toBe(
      "https://shop.tgcryptomarket.ru",
    );
  });

  it("returns null for empty input", () => {
    expect(suggestControlApiFromGrpcUrl("")).toBeNull();
    expect(suggestControlApiFromGrpcUrl("   ")).toBeNull();
  });
});

describe("resolveControlApiPrefill", () => {
  const grpc = "http://shop.tgcryptomarket.ru:50051";

  it("prefers GetStatus public over heuristic :8080", () => {
    expect(
      resolveControlApiPrefill({
        sameServerAsActive: true,
        savedBase: "http://shop.tgcryptomarket.ru:8080",
        serverPublicUrl: "https://shop.tgcryptomarket.ru",
        grpcBookmarkUrl: grpc,
      }),
    ).toBe("https://shop.tgcryptomarket.ru");
  });

  it("prefers host env public over GetStatus and heuristic", () => {
    expect(
      resolveControlApiPrefill({
        sameServerAsActive: true,
        savedBase: "http://shop.tgcryptomarket.ru:8080",
        hostEnvPublicUrl: "https://shop.tgcryptomarket.ru",
        serverPublicUrl: "https://other.example.com",
        grpcBookmarkUrl: grpc,
      }),
    ).toBe("https://shop.tgcryptomarket.ru");
  });

  it("keeps manual saved base when not heuristic :8080", () => {
    expect(
      resolveControlApiPrefill({
        sameServerAsActive: true,
        savedBase: "https://custom.example.com",
        serverPublicUrl: "https://shop.tgcryptomarket.ru",
        grpcBookmarkUrl: grpc,
      }),
    ).toBe("https://custom.example.com");
  });

  it("uses GetStatus public when saved empty", () => {
    expect(
      resolveControlApiPrefill({
        sameServerAsActive: true,
        savedBase: "",
        serverPublicUrl: "https://shop.tgcryptomarket.ru",
        grpcBookmarkUrl: grpc,
      }),
    ).toBe("https://shop.tgcryptomarket.ru");
  });

  it("falls back to https heuristic for public http gRPC when nothing else", () => {
    expect(
      resolveControlApiPrefill({
        sameServerAsActive: false,
        savedBase: "",
        grpcBookmarkUrl: grpc,
      }),
    ).toBe("https://shop.tgcryptomarket.ru");
  });
});

describe("isHeuristic8080ControlApiBase", () => {
  it("detects legacy :8080 derived from http gRPC :50051", () => {
    expect(
      isHeuristic8080ControlApiBase(
        "http://shop.tgcryptomarket.ru:8080",
        "http://shop.tgcryptomarket.ru:50051",
      ),
    ).toBe(true);
  });
});
