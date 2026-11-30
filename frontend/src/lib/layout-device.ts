import { useSyncExternalStore } from "react";

const phone = window.matchMedia("(max-width: 760px)");
function watchPhone(changed: () => void) {
  phone.addEventListener("change", changed);
  return () => phone.removeEventListener("change", changed);
}

export function useLayoutDevice(): "phone" | "computer" {
  return useSyncExternalStore(watchPhone, () => phone.matches) ? "phone" : "computer";
}
