import { shapeOf } from "@/lib/vehicleShape";

describe("shapeOf", () => {
  it("maps vehicle classes to silhouettes", () => {
    expect(shapeOf("VC_SUPER")).toBe("sport");
    expect(shapeOf("vc_suv")).toBe("suv");
    expect(shapeOf("VC_MOTORCYCLE")).toBe("moto");
    expect(shapeOf("VC_VAN")).toBe("van");
    expect(shapeOf("VC_SEDAN")).toBe("sedan");
    expect(shapeOf("")).toBe("sedan");
    expect(shapeOf(undefined)).toBe("sedan");
  });
});
