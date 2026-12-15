export const ROUTES = ["home", "history", "dictionary", "snippets", "styles", "settings", "onboarding"] as const;
export type Route = (typeof ROUTES)[number];

function parse(hash: string): Route {
  const name = hash.replace(/^#\/?/, "").split(/[/?]/)[0];
  return (ROUTES as readonly string[]).includes(name) ? (name as Route) : "home";
}

class Router {
  current = $state<Route>(parse(location.hash));

  constructor() {
    window.addEventListener("hashchange", () => (this.current = parse(location.hash)));
  }

  go(route: Route): void {
    location.hash = `#/${route}`;
    this.current = route;
  }
}

export const router = new Router();
