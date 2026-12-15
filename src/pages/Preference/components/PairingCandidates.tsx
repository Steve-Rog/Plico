import { Button, Tag } from "antd";
import type { FC } from "react";
import { useTranslation } from "react-i18next";
import { Virtuoso } from "react-virtuoso";
import type { PairingCandidate } from "@/types/lan";
import { cn } from "@/utils/cn";

interface PairingCandidatesProps {
  candidates: PairingCandidate[];
  pending: boolean;
  onPair: (candidateId: string) => void;
}

function candidateKey(_index: number, candidate: PairingCandidate) {
  return candidate.id;
}

/** Discovery names are hints. The comparison step verifies the peer before trust is saved. */
export const PairingCandidates: FC<PairingCandidatesProps> = (props) => {
  const { candidates, pending, onPair } = props;
  const { t } = useTranslation("preferences");

  function renderCandidate(_index: number, candidate: PairingCandidate) {
    function pair() {
      onPair(candidate.id);
    }

    return (
      <div className="flex h-12 items-center justify-between gap-3 border-ant-border-secondary border-b">
        <div className="flex min-w-0 items-center gap-2">
          <bdi className="truncate font-medium" title={candidate.name}>
            {candidate.name}
          </bdi>
          {candidate.known ? <Tag>{t("lanDevices.pair.known")}</Tag> : null}
        </div>
        <Button
          aria-label={t("lanDevices.pair.pairLabel", { name: candidate.name })}
          disabled={pending}
          onClick={pair}
          size="small"
        >
          {t("lanDevices.pair.pair")}
        </Button>
      </div>
    );
  }

  return (
    <Virtuoso
      className={cn("min-h-12", {
        "h-12": candidates.length === 1,
        "h-24": candidates.length === 2,
        "h-36": candidates.length >= 3,
      })}
      computeItemKey={candidateKey}
      data={candidates}
      increaseViewportBy={96}
      initialItemCount={Math.min(candidates.length, 3)}
      itemContent={renderCandidate}
    />
  );
};
