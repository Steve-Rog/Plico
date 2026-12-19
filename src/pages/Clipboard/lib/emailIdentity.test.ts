import { describe, expect, it } from "vitest";
import { emailIdentity } from "./emailIdentity";

describe("emailIdentity", () => {
  it.each([
    ["luca.bianchi@example.com", "Luca Bianchi", "LB"],
    ["m.rossi85@example.com", "Rossi", "R"],
    ["info@azienda.it", "Azienda", "A"],
    ["mailto:ana_maria-lopez+news@example.com", "Ana Maria Lopez", "AM"],
    ["NO-REPLY+newsletter@mx.example.com", "Example", "E"],
    ["a.123@example.com", "Example", "E"],
    ["info@example.co.uk", "Example", "E"],
    ["support@mail.azienda.com.br", "Azienda", "A"],
    ["张伟@example.com", "张伟", "张"],
    ["", "", ""],
  ])("derives the identity for %s", (address, name, initials) => {
    expect(emailIdentity(address)).toEqual({ initials, name });
  });
});
