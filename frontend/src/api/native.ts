export type WindowMode = 'expanded' | 'slim' | 'pro'

interface NativeState {
  mode?: WindowMode
  always_on_top?: boolean
}

declare global {
  interface Window {
    __CLEANPULSE_NATIVE__?: boolean
    __CLEANPULSE_WINDOW_STATE__?: NativeState
    __cleanpulseSetMode?: (mode: WindowMode) => void
    __cleanpulseSetTop?: (enabled: boolean) => void
    ipc?: {
      postMessage: (msg: string) => void
    }
  }
}

export const isNative = () => Boolean(window.__CLEANPULSE_NATIVE__ && window.ipc)

function post(payload: Record<string, unknown>) {
  if (window.ipc && typeof window.ipc.postMessage === 'function') {
    window.ipc.postMessage(JSON.stringify(payload))
  }
}

export const nativeBridge = {
  getInitialState: (): NativeState => window.__CLEANPULSE_WINDOW_STATE__ || {},
  setWindowMode: (mode: WindowMode) => post({ cmd: 'set_mode', mode }),
  setAlwaysOnTop: (enabled: boolean) => post({ cmd: 'set_always_on_top', enabled }),
  dragWindow: () => post({ cmd: 'drag_window' }),
  minimize: () => post({ cmd: 'minimize' }),
  toggleMaximize: () => post({ cmd: 'toggle_maximize' }),
  hideToTray: () => post({ cmd: 'hide_to_tray' }),
  restoreProxy: () => post({ cmd: 'restore_proxy' }),
  quit: () => post({ cmd: 'quit' }),
}
