import { GlassLayer } from "./kit.js";
import { solid, useQuery } from "./query";

/** White glass for something the page already has, which has to carry `data-glass-host`. */
export function Backing() {
  const isSolid = useQuery(solid);
  return <GlassLayer surface="frosted" look={{ color: isSolid ? "#ffffff" : "#ffffff99" }} swell={false} floating />;
}
