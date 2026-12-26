import { create } from 'zustand';

/**
 * Agent product logos as extracted from each client's own executable
 * (`agent id -> data URL`). Populated from every environment snapshot.
 */
interface AgentLogoState {
  logos: Record<string, string>;
  setLogos: (logos: Record<string, string>) => void;
}

export const useAgentLogos = create<AgentLogoState>((set) => ({
  logos: {},
  setLogos: (logos) => set({ logos }),
}));
