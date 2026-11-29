export type BodyShape = "sport" | "sedan" | "suv" | "van" | "moto";

/** `vehicleClass` from vehicles.meta → a silhouette; unknown → sedan shape. */
export function shapeOf(vehicleClass: string | undefined): BodyShape {
  switch ((vehicleClass ?? "").toUpperCase()) {
    case "VC_SUPER":
    case "VC_SPORT":
    case "VC_SPORT_CLASSIC":
      return "sport";
    case "VC_SUV":
    case "VC_OFF_ROAD":
      return "suv";
    case "VC_VAN":
    case "VC_COMMERCIAL":
    case "VC_INDUSTRIAL":
    case "VC_UTILITY":
    case "VC_SERVICE":
    case "VC_EMERGENCY":
      return "van";
    case "VC_MOTORCYCLE":
    case "VC_CYCLE":
      return "moto";
    default:
      return "sedan";
  }
}
