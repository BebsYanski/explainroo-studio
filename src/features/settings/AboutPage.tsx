import { useCallback } from "react";
import { Database, ShieldCheck } from "lucide-react";
import { Card, CardBody, CardHeader, ErrorState, PageHeader, Skeleton } from "../../components/ui";
import { getDbInfo } from "../../lib/api";
import { useAsync } from "../../lib/hooks";

export default function AboutPage() {
  const load = useCallback(() => getDbInfo(), []);
  const { data: info, error, reload } = useAsync(load);

  return (
    <div className="max-w-3xl">
      <PageHeader
        title="About"
        description="Explainroo Studio is a local-first desktop workspace for Explainroo. Explainroo stays responsible for production; Studio manages projects and will orchestrate and monitor runs."
      />
      <div className="space-y-4">
        <Card>
          <CardHeader title="Local database" icon={<Database size={16} />} description="Projects, settings and (later) run history" />
          <CardBody>
            {error && <ErrorState message={error} onRetry={reload} />}
            {!info && !error && <Skeleton className="h-10 w-full" />}
            {info && (
              <dl className="grid grid-cols-[8rem_1fr] gap-y-2 text-sm">
                <dt className="text-muted">Path</dt>
                <dd className="font-mono text-xs leading-5 break-all">{info.path}</dd>
                <dt className="text-muted">Schema version</dt>
                <dd>{info.schemaVersion}</dd>
              </dl>
            )}
          </CardBody>
        </Card>
        <Card>
          <CardHeader title="Your files" icon={<ShieldCheck size={16} />} />
          <CardBody className="space-y-1.5 text-sm text-muted">
            <p>Studio does not write into project folders. Registering, renaming, archiving and notes live only in Studio's database.</p>
            <p>Scanning only reads and never follows symbolic links.</p>
          </CardBody>
        </Card>
      </div>
    </div>
  );
}
