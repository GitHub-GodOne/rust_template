import { createContext, useContext } from "react";

export const SiteName = createContext("时序手记");
export const useSiteName = () => useContext(SiteName);
