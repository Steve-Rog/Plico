import { TAURI_COMMAND } from "@/constants/commands";
import type { PinboardRule, PinboardRuleInput } from "@/types/clipboard";
import { call } from "./core";

export const listPinboardRules = () => {
  return call<PinboardRule[]>(
    TAURI_COMMAND.LIST_AUTOMATIC_PINBOARD_RULES,
    "commands:labels.loadPinboardRules",
  );
};

export const createPinboardRule = (input: PinboardRuleInput) => {
  return call<PinboardRule>(
    TAURI_COMMAND.CREATE_AUTOMATIC_PINBOARD_RULE,
    "commands:labels.savePinboardRule",
    { input },
  );
};

export const updatePinboardRule = (id: string, input: PinboardRuleInput) => {
  return call<PinboardRule>(
    TAURI_COMMAND.UPDATE_AUTOMATIC_PINBOARD_RULE,
    "commands:labels.savePinboardRule",
    { id, input },
  );
};

export const deletePinboardRule = (id: string) => {
  return call<void>(
    TAURI_COMMAND.DELETE_AUTOMATIC_PINBOARD_RULE,
    "commands:labels.deletePinboardRule",
    { id },
  );
};
