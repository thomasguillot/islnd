import type { APIRoute } from "astro";
import { site } from "../site";

export const GET: APIRoute = () => new Response(`User-agent: *\n${site.indexable ? "Allow" : "Disallow"}: /\n`);
