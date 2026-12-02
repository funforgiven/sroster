export function notificationSignInHref(pathname: string) {
  const character = /^\/characters\/([1-9]\d{0,18})$/.exec(pathname);
  const validCharacter = character && character[0] === pathname && BigInt(character[1]) <= 9223372036854775807n;
  if (pathname === "/alerts" || pathname === "/notifications" || validCharacter) {
    return `/auth/login?notification_target=${encodeURIComponent(pathname)}`;
  }
  return "/auth/login";
}
