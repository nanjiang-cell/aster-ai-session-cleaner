import * as React from 'react';

import { cn } from '@/utils/cn';

/** Scrollable list container used inside the navigation and list panes. */
export const ScrollArea = React.forwardRef<HTMLDivElement, React.HTMLAttributes<HTMLDivElement>>(
  ({ className, ...props }, ref) => (
    <div ref={ref} className={cn('scroll-area', className)} {...props} />
  ),
);
ScrollArea.displayName = 'ScrollArea';
