export const HERE = "127.0.0.1";

export const isElsewhere = () => ![HERE, "localhost"].includes(location.hostname);

export const isLinuxWebKit = () => /Linux/.test(navigator.userAgent) && /AppleWebKit/.test(navigator.userAgent) && !/Chrom/.test(navigator.userAgent);
