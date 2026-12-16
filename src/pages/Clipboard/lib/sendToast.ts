import type { SendResult } from "@/types/lan";

/** What a "send to" toast offers next: send again, or pair the two devices again. */
export type SendToastAction = "repair" | "retry";

export type SendToastType = "error" | "info" | "success" | "warning";

/**
 * The button of an outcome. None for `unconfirmed`: the text may already be there, so sending it
 * again is not the obvious next step.
 */
export const resolveSendToastAction = (
  result: SendResult,
): SendToastAction | null => {
  switch (result) {
    case "busy":
    case "failed":
    case "offline":
      return "retry";
    case "notPaired":
      return "repair";
    default:
      return null;
  }
};

/**
 * The icon of an outcome: red for a card Plico does not send, amber for a problem to solve, muted
 * for what only needs time or attention.
 */
export const resolveSendToastType = (result: SendResult): SendToastType => {
  switch (result) {
    case "delivered":
      return "success";
    case "protected":
    case "sensitive":
    case "tooLarge":
      return "error";
    case "busy":
    case "cancelled":
    case "unconfirmed":
      return "info";
    default:
      return "warning";
  }
};
