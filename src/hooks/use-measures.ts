import { useEffect, useRef, useState } from "react";

import { isActive } from "@/hooks/use-generation";
import {
  projectMeasures,
  type Job,
  type Measures,
  type Project,
} from "@/lib/engine";

const nothingMeasured: Measures = { clips: [], lastBatch: null };

/** How long the last generations of the project took. They are read again each time a clip
 * is over. */
export function useMeasures(project: Project, jobs: Job[]) {
  const [measures, setMeasures] = useState(nothingMeasured);
  const lastRequest = useRef(0);
  // Changes when a clip starts or ends, but not at each progress.
  const finishedIds = jobs
    .filter((job) => !isActive(job))
    .map((job) => job.clip.id)
    .join();

  useEffect(() => {
    const request = ++lastRequest.current;
    projectMeasures(project.id).then(
      (measures) => {
        if (request === lastRequest.current) setMeasures(measures);
      },
      // Only information: the project itself reports its own problems.
      () => {},
    );
  }, [project.id, finishedIds]);

  return measures;
}
