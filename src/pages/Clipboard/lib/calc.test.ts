import { describe, expect, it } from "vitest";
import { evaluateCalc } from "./calc";

describe("evaluateCalc", () => {
  it.each<[string, number]>([
    ["1240*0,22", 272.8],
    ["(2+3)×4", 20],
    ["10 / 4 =", 2.5],
    ["10/4=", 2.5],
    ["12 - 3", 9],
    ["2 + 3 * 4", 14],
    ["(2 + 3) * 4", 20],
    ["20 / 4 / 5", 1],
    ["10/4", 2.5],
    ["10 - 4 - 3", 3],
    ["-5 + 3", -2],
    ["-(2+3)*2", -10],
    ["((1+2)*(3+4))", 21],
    ["(-2) * 3", -6],
    ["0.1 + 0.2", 0.3],
    ["5 - 5", 0],
    ["1,5 × 2", 3],
  ])("evaluates %s", (expression, result) => {
    expect(evaluateCalc(expression)).toBeCloseTo(result, 10);
  });

  it("never returns negative zero", () => {
    expect(Object.is(evaluateCalc("-0 * 5"), 0)).toBe(true);
    expect(Object.is(evaluateCalc("-1 / 300000000000"), 0)).toBe(true);
  });

  it.each([
    "1/0",
    "19/12/26",
    "1/2/3",
    "5 / (2 - 2)",
    "2^3",
    "12-3",
    "482-9130",
    "+39 347",
    "1240",
    "-5",
    "1+",
    "*2",
    "(1+2",
    "1+2)",
    "--5 + 1",
    "2 * -3",
    "1,240.50 + 1",
    "1 2 + 3",
    "x + 1",
    "1 + 1 = 2",
    "999999999999999 + 1",
    "100000000 * 10000000",
    `${"1+".repeat(32)}1`,
    "alert(1) + 1",
    "",
  ])("rejects %j", (expression) => {
    expect(evaluateCalc(expression)).toBeNull();
  });

  it("accepts 64 characters at most", () => {
    const expression = `${"1+".repeat(31)}11`;

    expect(expression).toHaveLength(64);
    expect(evaluateCalc(expression)).toBe(42);
    expect(evaluateCalc(`${expression}1`)).toBeNull();
  });
});
