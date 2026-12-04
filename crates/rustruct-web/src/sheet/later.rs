//! 後に回す処理の待ち方。一覧から選ぶ欄が、打った後の絞り込みの残りを描画の合間に（[`next_frame`]）、一覧の行を
//! ページの手が空いたときに（[`idle`]）進める。
//!
//! ブラウザでは `requestAnimationFrame` と `requestIdleCallback`（無いブラウザでは `setTimeout`）で待つ。
//! ブラウザの外（試験）には描画も手の空きも無いので、どちらも試験が [`pass`] で時を進めるまで待つ。SSG は欄を
//! 起こさない（effect を走らせない）ので、ここを待つことは無い

/// 次の描画の合間まで待つ
pub(crate) async fn next_frame() {
    browser::wait(browser::Wait::Frame).await;
}

/// ページの手が空くまで待ち、空いている残りの時間（ミリ秒。`requestIdleCallback` の `timeRemaining`）を返す。
/// 50 ミリ秒待っても手が空かなければ（何も描き直さないページでは、ブラウザが空きの時間を作らないことがある）
/// 待つのをやめて 40 を返す（400 行を一度に描いても long task にならなかった）。`requestIdleCallback` の無いブラウザ（Safari）では 16 ミリ秒の間を置いて、その間の
/// 半分を返す。ブラウザの外では 0
pub(crate) async fn idle() -> f64 {
    browser::wait(browser::Wait::Idle).await
}

#[cfg(target_arch = "wasm32")]
mod browser {
    use js_sys::{Function, Promise, Reflect};
    use wasm_bindgen::prelude::Closure;
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{IdleDeadline, IdleRequestOptions};

    /// 待つもの
    #[derive(Clone, Copy)]
    pub(super) enum Wait {
        Frame,
        Idle,
    }

    /// `requestIdleCallback` の無いブラウザ（Safari）で、手が空くのを待つ代わりに置く間（ミリ秒）
    const IDLE_FALLBACK: i32 = 16;

    /// 手が空くのを待つ長さの上限（ミリ秒。`requestIdleCallback` の `timeout`）
    const IDLE_TIMEOUT: u32 = 50;

    /// 上限まで待っても手が空かなかったときに、空いているとみなす時間（ミリ秒）
    const SPARE_AFTER_TIMEOUT: f64 = 40.0;

    pub(super) async fn wait(wait: Wait) -> f64 {
        let Some(window) = web_sys::window() else {
            return 0.0;
        };
        let promise = Promise::new(&mut |resolve: Function, _| {
            let asked = match wait {
                Wait::Frame => window.request_animation_frame(&resolve).is_ok(),
                Wait::Idle => {
                    let options = IdleRequestOptions::new();
                    options.set_timeout(IDLE_TIMEOUT);
                    Reflect::has(&window, &"requestIdleCallback".into()).unwrap_or(false)
                        && window
                            .request_idle_callback_with_options(&resolve, &options)
                            .is_ok()
                }
            };
            if !asked {
                let resolve = Closure::once_into_js(move || {
                    _ = resolve.call0(&JsValue::NULL);
                });
                _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
                    resolve.unchecked_ref(),
                    IDLE_FALLBACK,
                );
            }
        });
        match JsFuture::from(promise)
            .await
            .map(JsCast::dyn_into::<IdleDeadline>)
        {
            Ok(Ok(deadline)) if deadline.did_timeout() => SPARE_AFTER_TIMEOUT,
            Ok(Ok(deadline)) => deadline.time_remaining(),
            _ => f64::from(IDLE_FALLBACK) / 2.0,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod browser {
    use std::cell::{Cell, RefCell};
    use std::future::Future;
    use std::pin::Pin;
    use std::task::{Context, Poll, Waker};

    /// 待つもの。ブラウザの外では区別しない
    pub(super) enum Wait {
        Frame,
        Idle,
    }

    thread_local! {
        /// 進めた時の回数
        static NOW: Cell<u64> = const { Cell::new(0) };
        /// 時が進むのを待っている処理
        static WAITING: RefCell<Vec<Waker>> = const { RefCell::new(Vec::new()) };
    }

    pub(super) fn wait(_: Wait) -> impl Future<Output = f64> {
        Until {
            after: NOW.with(Cell::get),
        }
    }

    /// 時が `after` の次に進むまで待つ
    struct Until {
        after: u64,
    }

    impl Future for Until {
        type Output = f64;

        fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<f64> {
            if NOW.with(Cell::get) > self.after {
                return Poll::Ready(0.0);
            }
            WAITING.with(|waiting| waiting.borrow_mut().push(cx.waker().clone()));
            Poll::Pending
        }
    }

    /// 時を 1 つ進め、待っていた処理を起こす。待っていた処理があったか
    #[cfg(test)]
    pub(crate) fn pass() -> bool {
        NOW.with(|now| now.set(now.get() + 1));
        let waiting = WAITING.with(|waiting| std::mem::take(&mut *waiting.borrow_mut()));
        let any = !waiting.is_empty();
        for waker in waiting {
            waker.wake();
        }
        any
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) use browser::pass;
