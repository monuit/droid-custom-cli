export interface RunSummary {
  id: string;
  created_at: string;
  status: string;
  command: string;
}

export interface StepViewModel {
  id: string;
  idx: number;
  name: string;
  status: string;
}
