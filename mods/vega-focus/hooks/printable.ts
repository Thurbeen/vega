const TERMINAL_SEQUENCE = /\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|(?:\x1b\[|\x9b)[0-?]*[ -/]*[@-~]|\x1b./g
const CONTROL = /[\x00-\x08\x0b-\x1f\x7f-\x9f]/g

export const printable = (text: string) => text.replace(TERMINAL_SEQUENCE, '').replace(CONTROL, '')
export const oneLine = (text: string) => printable(text.replace(/\s+/g, ' ')).trim()
