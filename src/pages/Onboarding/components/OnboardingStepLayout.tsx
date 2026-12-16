import type { FC, ReactNode } from "react";
import ScrollArea from "@/components/ScrollArea";
import { cn } from "@/utils/cn";
import StepHero from "./StepHero";

interface OnboardingStepLayoutProps {
  children: ReactNode;
  contentClassName?: string;
  description: ReactNode;
  /** The content takes the free height and scrolls by itself, instead of the step scrolling it. */
  fill?: boolean;
  icon: ReactNode;
  iconClassName?: string;
  title: ReactNode;
}

const OnboardingStepLayout: FC<OnboardingStepLayoutProps> = (props) => {
  const {
    children,
    contentClassName,
    description,
    fill = false,
    icon,
    iconClassName,
    title,
  } = props;

  return (
    <div className="flex min-h-0 flex-1 flex-col justify-center px-10">
      <StepHero
        description={description}
        icon={icon}
        iconClassName={iconClassName}
        title={title}
      />

      {fill ? (
        <div className="mt-8 min-h-0 flex-1">{children}</div>
      ) : (
        <ScrollArea
          className="-mx-4 mt-8 min-h-0 overscroll-contain"
          contentClassName={cn("px-4", contentClassName)}
        >
          {children}
        </ScrollArea>
      )}
    </div>
  );
};

export default OnboardingStepLayout;
