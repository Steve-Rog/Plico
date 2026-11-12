import clsx, { type ClassValue } from "clsx";
import { twMerge } from "tailwind-merge";

/**
 * Conditional className helper: clsx combines, tailwind-merge removes conflicting classes.
 * A later atomic class of the same family wins (px-3 over px-2, a bg-* over an earlier bg-*),
 * so a className passed by the parent is never overridden by the base className.
 * Recommended: cn("base", { "extra": cond }, propsClassName)
 */
export const cn = (...inputs: ClassValue[]): string => {
  return twMerge(clsx(inputs));
};
