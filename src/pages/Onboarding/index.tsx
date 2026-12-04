import { useEventListener } from "ahooks";
import type { FC } from "react";
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useSnapshot } from "valtio";
import { finishOnboarding, setOnboardingStep } from "@/commands";
import { settingsState } from "@/stores/settings";
import { log } from "@/utils/log";
import { isCompositionKey } from "@/utils/typeToSearch";
import OnboardingActions from "./components/OnboardingActions";
import OnboardingShell from "./components/OnboardingShell";
import { ONBOARDING_STEPS } from "./steps";
import type { OnboardingStepActions } from "./types";

const LAST_STEP_INDEX = ONBOARDING_STEPS.length - 1;

const Onboarding: FC = () => {
  const { t } = useTranslation("onboarding");
  const settings = useSnapshot(settingsState);
  const [activeIndex, setActiveIndex] = useState(() => {
    return clampStepIndex(settingsState.onboarding.lastStep);
  });
  const [transitionDirection, setTransitionDirection] = useState<1 | -1>(1);
  const [actionLoading, setActionLoading] = useState(false);
  const [stepActions, setStepActions] = useState<OnboardingStepActions | null>(
    null,
  );
  const [finishLoading, setFinishLoading] = useState(false);

  useEffect(() => {
    setActiveIndex(clampStepIndex(settings.onboarding.lastStep));
  }, [settings.onboarding.lastStep]);

  const currentStep = ONBOARDING_STEPS[activeIndex] ?? ONBOARDING_STEPS[0];
  const StepComponent = currentStep.component;
  const stepId = currentStep.id;
  const activeStepIdRef = useRef(stepId);
  activeStepIdRef.current = stepId;
  const isFirstStep = activeIndex === 0;
  const isLastStep = activeIndex === LAST_STEP_INDEX;
  const nextText = isFirstStep
    ? t("actions.start")
    : isLastStep
      ? t("actions.finish")
      : t("actions.next");

  const moveToStep = async (nextIndex: number) => {
    const normalizedIndex = clampStepIndex(nextIndex);
    const direction = normalizedIndex >= activeIndex ? 1 : -1;

    setTransitionDirection(direction);

    await setOnboardingStep(normalizedIndex);
    setStepActions(null);
    setActionLoading(false);
    setActiveIndex(normalizedIndex);
  };

  /**
   * The step that fades out stays mounted for its exit animation with its old callbacks; only the
   * active step may change the shared action bar.
   */
  const handleActionsChange = useCallback(
    (actions: OnboardingStepActions | null) => {
      if (activeStepIdRef.current !== stepId) return;

      setStepActions(actions);
    },
    [stepId],
  );

  const handleActionLoadingChange = useCallback(
    (loading: boolean) => {
      if (activeStepIdRef.current !== stepId) return;

      setActionLoading(loading);
    },
    [stepId],
  );

  const handlePrevious = async () => {
    await moveToStep(activeIndex - 1);
  };

  const handleNextStep = async () => {
    await moveToStep(activeIndex + 1);
  };

  const handleFinish = async () => {
    if (finishLoading) return;

    setFinishLoading(true);

    try {
      await finishOnboarding();
    } catch (error) {
      // `call` already showed the error toast; the window stays open so the user can retry.
      log.warn("finish onboarding failed", error);
    } finally {
      setFinishLoading(false);
    }
  };

  const handleNext = async () => {
    if (isLastStep) {
      await handleFinish();
      return;
    }

    await handleNextStep();
  };

  const handleStepExtra = async () => {
    await stepActions?.onExtra?.();
  };

  const handleStepNext = async () => {
    if (stepActions?.onNext) {
      await stepActions.onNext();
      return;
    }

    await handleNext();
  };

  /**
   * Enter goes on (as the main button), Esc closes like the window's close button, only while
   * nothing has the focus: a focused control (a button Enter clicks, a field, the shortcut
   * recorder Esc cancels, an open dialog) keeps its keys. A held Enter does not skip steps.
   */
  const handleWindowKeyDown = async (event: KeyboardEvent) => {
    if (event.defaultPrevented || event.repeat || isCompositionKey(event)) {
      return;
    }
    if (event.key !== "Enter" && event.key !== "Escape") return;
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) {
      return;
    }
    if (hasFocusedControl()) return;

    event.preventDefault();

    if (event.key === "Escape") {
      await handleFinish();
      return;
    }

    if (actionLoading || finishLoading || stepActions?.nextDisabled) return;

    await handleStepNext();
  };

  useEventListener("keydown", handleWindowKeyDown);

  return (
    <OnboardingShell
      actions={
        <OnboardingActions
          backText={t("actions.previous")}
          extraText={stepActions?.extraText}
          loading={actionLoading || finishLoading}
          nextDisabled={stepActions?.nextDisabled ?? false}
          nextText={stepActions?.nextText ?? nextText}
          onBack={handlePrevious}
          onExtra={stepActions?.onExtra ? handleStepExtra : void 0}
          onNext={handleStepNext}
          showBack={!isFirstStep}
        />
      }
      activeIndex={activeIndex}
      activeStepId={currentStep.id}
      closeText={t("actions.close")}
      direction={transitionDirection}
      onClose={handleFinish}
      steps={ONBOARDING_STEPS}
    >
      <StepComponent
        onActionLoadingChange={handleActionLoadingChange}
        onActionsChange={handleActionsChange}
        requestNext={handleNextStep}
      />
    </OnboardingShell>
  );
};

export default Onboarding;

/**
 * Whether a control has the keyboard focus (anything but the page itself).
 */
function hasFocusedControl() {
  const active = document.activeElement;

  return active !== null && active !== document.body;
}

function clampStepIndex(step: number) {
  return Math.max(0, Math.min(step, LAST_STEP_INDEX));
}
