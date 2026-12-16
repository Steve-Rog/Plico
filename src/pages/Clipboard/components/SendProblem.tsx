import { Button } from "antd";
import type { FC } from "react";
import { useTranslation } from "react-i18next";
import type { SendOutcomeText } from "@/types/lan";
import type { SendToastAction } from "../lib/sendToast";

interface SendProblemProps {
  action: SendToastAction | null;
  problem: SendOutcomeText;
  onAction: () => void;
}

/**
 * Body of the toast of a send that did not deliver: what happened, what to do, and one button.
 */
const SendProblem: FC<SendProblemProps> = (props) => {
  const { action, problem, onAction } = props;
  const { t } = useTranslation("clipboard");

  return (
    <span className="inline-flex max-w-120 items-center gap-3 text-left align-top">
      <span className="flex min-w-0 flex-col">
        <span className="break-words">{problem.title}</span>
        <span className="break-words text-ant-secondary text-xs">
          {problem.body}
        </span>
      </span>
      {action && (
        <Button className="shrink-0" onClick={onAction} size="small">
          {t(`send.${action}`)}
        </Button>
      )}
    </span>
  );
};

export default SendProblem;
