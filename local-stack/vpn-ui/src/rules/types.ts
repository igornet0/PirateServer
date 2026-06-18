export type RuleBundleEdit = {
  domains: string[];
  domainPatterns: string[];
  ips: string[];
  categoriesOur?: unknown;
};

export type DefaultRulesBundlesForm = {
  block: RuleBundleEdit;
  pass: RuleBundleEdit;
  our: RuleBundleEdit;
};

export type DefaultRulesMeta = {
  blockJson?: string | null;
  passJson?: string | null;
  ourJson?: string | null;
  trafficRuleSource: string;
};

export type RulesTab = "block" | "pass" | "our";
