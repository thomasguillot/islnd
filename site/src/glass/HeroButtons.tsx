import { WaterButton } from "@islnd/glass/page";
import { links } from "../site";

export const HeroButtons = () => (
  <>
    <WaterButton kind="white" className="button" href={links.download}>
      Download for Mac
    </WaterButton>
    <WaterButton kind="clear" className="button" href={links.repository}>
      View on GitHub
    </WaterButton>
  </>
);
