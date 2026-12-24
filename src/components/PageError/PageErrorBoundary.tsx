import { Component, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/Button/Button";
import { EmptyState } from "@/components/ui/EmptyState/EmptyState";

/** What shows in place of a page (or the whole desk) whose drawing failed. */
function PageError({ onRetry }: { onRetry: () => void }) {
  const { t } = useTranslation();
  return (
    <EmptyState
      tone="error"
      title={t("pageError.title")}
      detail={t("pageError.detail")}
      actions={
        <Button size="sm" onClick={onRetry}>
          {t("common.retry")}
        </Button>
      }
    />
  );
}

/**
 * Keeps one failing page from blanking the window. React removes the whole
 * tree when nothing catches a drawing error, menu and Stop buttons included.
 * `onRetry`: what Try again does instead of drawing the children again.
 */
export class PageErrorBoundary extends Component<{ children: ReactNode; onRetry?: () => void }, { failed: boolean }> {
  state = { failed: false };

  static getDerivedStateFromError() {
    return { failed: true };
  }

  render() {
    if (!this.state.failed) return this.props.children;
    return <PageError onRetry={this.props.onRetry ?? (() => this.setState({ failed: false }))} />;
  }
}
