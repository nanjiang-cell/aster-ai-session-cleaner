import { create } from 'zustand';

interface DataRevisionState {
  revision: number;
  /** Signals that local data changed (favorite/tags/manual attribution/rescan) so lists reload. */
  bump: () => void;
}

export const useDataRevision = create<DataRevisionState>((set) => ({
  revision: 0,
  bump: () => set((state) => ({ revision: state.revision + 1 })),
}));
