import { useCallback, useEffect, useRef, useState } from "react";
import { appDetails, type Details, type Failure } from "../bindings";

/** What only the settings of an app need to know. */
export function useDetails(id: string | undefined) {
  const [details, setDetails] = useState<Details | null>(null);
  const [failure, setFailure] = useState<Failure | null>(null);
  const question = useRef(0);

  const read = useCallback(async () => {
    if (!id) return;
    const asked = ++question.current;
    try {
      const found = await appDetails(id);
      if (asked !== question.current) return;
      setDetails(found);
      setFailure(null);
    } catch (error) {
      if (asked === question.current) setFailure(error as Failure);
    }
  }, [id]);

  useEffect(() => void read(), [read]);
  return { details, failure, read };
}
