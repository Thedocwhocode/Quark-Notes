import { describe, expect, it } from "vitest";
import { getConfig } from "@testing-library/react";
import { patientWaits } from "./waits";

patientWaits(3000);

describe("patientWaits", () => {
  it("gives the file's waits the patience asked for", () => {
    expect(getConfig().asyncUtilTimeout).toBe(3000);
  });
});
