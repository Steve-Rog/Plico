import { Alert, Button, Modal, Spin } from "antd";
import { AnimatePresence, motion, useIsPresent } from "motion/react";
import {
  type FC,
  type PropsWithChildren,
  type RefObject,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { useTranslation } from "react-i18next";
import { lanPairAccept, lanPairConfirm, lanPairWith } from "@/commands";
import type { LanStatus, PairedDevice } from "@/types/lan";
import { cn } from "@/utils/cn";
import type { lanAlert } from "./lanPresentation";
import { PairingCandidates } from "./PairingCandidates";
import {
  needsPairingCancel,
  type PairingSession,
  pairingCountdown,
  pairingSearchStatus,
  pairingView,
} from "./pairingPresentation";
import type { useLanPairing } from "./useLanPairing";

interface PairingModalProps {
  pairing: ReturnType<typeof useLanPairing>;
  peers: PairedDevice[];
  status: LanStatus;
  alert: ReturnType<typeof lanAlert>;
  shouldReduceMotion: boolean;
  onCheckNetwork: () => void;
}

interface PairingStepProps extends PairingModalProps {
  session: PairingSession;
  dialogShown: RefObject<boolean>;
  now: number;
}

/** Renders the active pairing step and keeps outgoing controls out of the focus order. */
const PairingStep: FC<PairingStepProps> = (props) => {
  const {
    alert,
    dialogShown,
    now,
    onCheckNetwork,
    pairing,
    peers,
    session,
    shouldReduceMotion,
    status,
  } = props;
  const { t } = useTranslation("preferences");
  const present = useIsPresent();
  const focusTarget = useRef<HTMLDivElement>(null);
  const { snapshot, peerName, emptySince } = session;
  const view = pairingView(snapshot, peers);

  useLayoutEffect(() => {
    if (dialogShown.current)
      focusTarget.current?.focus({ preventScroll: true });
  }, [dialogShown]);

  function pair(candidateId: string) {
    pairing.run(() => {
      return lanPairWith(candidateId);
    });
  }

  function accept() {
    pairing.run(() => {
      return lanPairAccept(true);
    });
  }

  function reject() {
    pairing.run(() => {
      return lanPairAccept(false);
    });
  }

  function match() {
    pairing.run(() => {
      return lanPairConfirm(true);
    });
  }

  function differ() {
    pairing.run(() => {
      return lanPairConfirm(false);
    });
  }

  function checkNetwork() {
    void pairing.close();
    onCheckNetwork();
  }

  /** Renders the picker, an active exchange, or an outcome with its available actions. */
  function renderStep() {
    switch (snapshot.state) {
      case "closed":
        return null;
      case "open": {
        const problem = alert?.type !== "info" ? alert?.code : void 0;
        const search = pairingSearchStatus(emptySince, now, problem !== void 0);

        return (
          <>
            <p className="m-0 break-words">
              {t(`lanDevices.pair.hint.${status.deviceKind}`, {
                name: status.deviceName,
              })}
            </p>
            {snapshot.candidates.length > 0 ? (
              <PairingCandidates
                candidates={snapshot.candidates}
                onPair={pair}
                pending={pairing.pending}
              />
            ) : null}
            {search === "networkProblem" && problem ? (
              <Alert
                showIcon
                title={t(`lanDevices.alerts.${problem}.title`)}
                type={alert?.type}
              />
            ) : null}
            {search === "noneFound" ? (
              <Alert
                description={t("lanDevices.pair.noneFound.body")}
                showIcon
                title={t("lanDevices.pair.noneFound.title")}
                type="info"
              />
            ) : null}
            {search ? (
              <Progress label={t("lanDevices.pair.searching")} />
            ) : null}
          </>
        );
      }
      case "waitingAccept":
        return (
          <Progress
            label={t("lanDevices.pair.waitAccept", { name: snapshot.name })}
          />
        );
      case "request":
        return (
          <>
            <div className="font-medium">
              {t("lanDevices.pair.request.title")}
            </div>
            <p className="m-0 break-words">
              {t(`lanDevices.pair.request.${status.deviceKind}`, {
                name: snapshot.name,
              })}
            </p>
            <Actions>
              <Button disabled={pairing.pending} onClick={reject}>
                {t("lanDevices.pair.reject")}
              </Button>
              <Button
                disabled={pairing.pending}
                onClick={accept}
                type="primary"
              >
                {t("lanDevices.pair.accept")}
              </Button>
            </Actions>
          </>
        );
      case "compare":
        return (
          <>
            <div className="font-medium">
              {t("lanDevices.pair.compare.title")}
            </div>
            <p className="m-0 break-words">
              {t("lanDevices.pair.compare.body", { name: snapshot.peerName })}
            </p>
            {present ? (
              <div
                className="my-2 rounded-2 bg-ant-layout p-4 text-center font-mono text-3xl tracking-widest"
                dir="ltr"
              >
                {snapshot.code.slice(0, 3)} {snapshot.code.slice(3)}
              </div>
            ) : null}
            <p className="m-0 text-ant-secondary text-sm">
              {t("lanDevices.pair.attempt", {
                attempt: snapshot.attempt,
                max: snapshot.maxAttempts,
              })}
            </p>
            <Actions>
              <Button disabled={pairing.pending} onClick={differ}>
                {t("lanDevices.pair.differ")}
              </Button>
              <Button disabled={pairing.pending} onClick={match}>
                {t("lanDevices.pair.match")}
              </Button>
            </Actions>
          </>
        );
      case "waitingConfirm":
        return (
          <Progress
            label={t("lanDevices.pair.waitConfirm", {
              name: snapshot.peerName,
            })}
          />
        );
      case "checking":
        return <Progress label={t("lanDevices.pair.checking")} />;
      case "paired": {
        const device = { name: snapshot.name };
        const key = `lanDevices.pair.${view}`;
        const titleKey =
          view === "selfCannotReceive" || view === "oneSided"
            ? `${key}.title.${status.deviceKind}`
            : `${key}.title`;
        const bodyKey =
          view === "peerCannotReceive" && snapshot.canReceive === null
            ? `${key}.unconfirmed`
            : `${key}.body`;

        return (
          <>
            <Alert
              description={t(bodyKey, device)}
              showIcon
              title={t(titleKey, device)}
              type={view === "done" ? "success" : "warning"}
            />
            <Actions>
              {view === "selfCannotReceive" ? (
                <Button onClick={checkNetwork}>
                  {t("lanDevices.pair.check")}
                </Button>
              ) : null}
              {view === "oneSided" ? (
                <Button disabled={pairing.pending} onClick={pairing.open}>
                  {t("lanDevices.pair.pairAgain")}
                </Button>
              ) : null}
              <Button onClick={pairing.close} type="primary">
                {t("lanDevices.pair.finish")}
              </Button>
            </Actions>
          </>
        );
      }
      case "failed": {
        const key = `lanDevices.pair.${view}`;
        const titleKey =
          view === "rejected" && !peerName ? `${key}.unknown` : `${key}.title`;
        const bodyKey =
          view === "cancelledRemote" && !peerName
            ? `${key}.unknown`
            : `${key}.body`;
        const device = { name: peerName ?? "" };
        const reopen = view === "expired" || view === "limit";
        const retry = !reopen && snapshot.attemptsLeft > 0;

        return (
          <>
            <Alert
              description={
                t(bodyKey, { ...device, defaultValue: "" }) || void 0
              }
              showIcon
              title={t(titleKey, device)}
              type="warning"
            />
            <Actions>
              <Button onClick={pairing.close}>
                {t("lanDevices.pair.finish")}
              </Button>
              {reopen || retry ? (
                <Button
                  disabled={pairing.pending}
                  onClick={pairing.open}
                  type="primary"
                >
                  {reopen
                    ? t("lanDevices.pair.reopen")
                    : t("lanDevices.pair.retryLeft", {
                        count: snapshot.attemptsLeft,
                      })}
                </Button>
              ) : null}
            </Actions>
          </>
        );
      }
    }
  }

  return (
    <motion.div
      animate={{ opacity: 1 }}
      aria-hidden={!present}
      className={cn("flex flex-col gap-2 outline-none", {
        "pointer-events-none absolute inset-x-0 top-0": !present,
      })}
      exit={{ opacity: 0 }}
      inert={!present}
      initial={{ opacity: shouldReduceMotion ? 1 : 0 }}
      ref={focusTarget}
      tabIndex={-1}
      transition={{ duration: shouldReduceMotion ? 0 : 0.12, ease: "easeOut" }}
    >
      {renderStep()}
    </motion.div>
  );
};

const Progress: FC<{ label: string }> = (props) => {
  const { label } = props;

  return (
    <div
      className="flex items-center gap-2 break-words text-ant-secondary"
      role="status"
    >
      <Spin aria-hidden="true" size="small" />
      {label}
    </div>
  );
};

const Actions: FC<PropsWithChildren> = (props) => {
  const { children } = props;

  return (
    <div className="mt-3 flex flex-wrap justify-end gap-2">{children}</div>
  );
};

/** Shows Rust's most recent pairing snapshot with a local countdown and empty-picker hint. */
export const PairingModal: FC<PairingModalProps> = (props) => {
  const { pairing } = props;
  const { t } = useTranslation("preferences");
  const { session } = pairing;
  const [now, setNow] = useState(Date.now);
  const dialogShown = useRef(false);
  const deadline =
    session &&
    session.snapshot.state !== "checking" &&
    needsPairingCancel(session.snapshot)
      ? session.deadline
      : null;

  useEffect(() => {
    if (deadline === null) return;

    function tick() {
      setNow(Date.now());
    }

    tick();
    const timer = window.setInterval(tick, 1000);

    return () => {
      window.clearInterval(timer);
    };
  }, [deadline]);

  function updateDialogShown(shown: boolean) {
    dialogShown.current = shown;
  }

  return (
    <Modal
      afterOpenChange={updateDialogShown}
      centered
      destroyOnHidden
      footer={null}
      mask={{ closable: false }}
      onCancel={pairing.close}
      open={session !== null}
      title={
        <span className="flex items-center gap-3">
          {t("schema.settings.lan.add.title")}
          {deadline !== null ? (
            <span
              className="font-normal text-ant-secondary text-sm tabular-nums"
              role="timer"
            >
              {pairingCountdown(deadline, now)}
            </span>
          ) : null}
        </span>
      }
    >
      <div className="relative">
        <AnimatePresence initial={false}>
          {session ? (
            <PairingStep
              {...props}
              dialogShown={dialogShown}
              key={pairingView(session.snapshot, props.peers)}
              now={now}
              session={session}
            />
          ) : null}
        </AnimatePresence>
      </div>
    </Modal>
  );
};
