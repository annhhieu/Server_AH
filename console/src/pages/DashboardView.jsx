import { useEffect, useState } from "react";
import { Link, useParams } from "react-router-dom";
import { api } from "../api";
import { DashboardGrid } from "../dashboard/widgets";
import { Button, PageHeader } from "../components/ui";
import Icon from "../components/Icon";

export default function DashboardView() {
  const { id } = useParams();
  const [dash, setDash] = useState(null);
  const [error, setError] = useState("");

  useEffect(() => {
    api(`/api/v1/dashboards/${id}`)
      .then(setDash)
      .catch((e) => setError(e.message));
  }, [id]);

  if (error) return <p className="err">{error}</p>;
  if (!dash) return <p className="muted">Loading dashboard…</p>;

  return (
    <>
      <PageHeader
        title={dash.title}
        subtitle={dash.description || dash.template_key || "Custom dashboard"}
        actions={
          <>
            <Link to="/dashboards">
              <Button variant="ghost" icon="arrow_back">
                All dashboards
              </Button>
            </Link>
            <Button
              variant="outline"
              icon="fullscreen"
              onClick={() => document.documentElement.requestFullscreen?.()}
            >
              Fullscreen
            </Button>
          </>
        }
      />

      <div className="db-meta">
        <Icon name="grid_view" size={18} />
        <span>
          {dash.configuration?.columns || 24}-column grid ·{" "}
          {dash.configuration?.widgets?.length || 0} widgets
        </span>
        {dash.template_key && (
          <span className="mono muted">template: {dash.template_key}</span>
        )}
      </div>

      <DashboardGrid configuration={dash.configuration} />
    </>
  );
}
