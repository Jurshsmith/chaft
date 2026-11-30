#pragma once

#include <QThreadPool>

#include <atomic>
#include <functional>
#include <memory>

namespace chaft::desktop {

/// Bounded background worker executor for blocking Rust FFI operations.
///
/// Replaces ad-hoc `QThread::create` spawns with a bounded `QThreadPool` and an
/// atomic shutdown/alive token so background work never touches destroyed
/// QObjects and drains cleanly on application exit.
class RuntimeExecutor {
public:
  explicit RuntimeExecutor(int maxThreads = 4);
  ~RuntimeExecutor();

  RuntimeExecutor(const RuntimeExecutor &) = delete;
  RuntimeExecutor &operator=(const RuntimeExecutor &) = delete;

  using AliveToken = std::shared_ptr<std::atomic<bool>>;

  AliveToken aliveToken() const noexcept { return m_alive; }
  bool isShuttingDown() const noexcept {
    return !m_accepting.load(std::memory_order_acquire);
  }

  /// Submits `work` to the bounded pool if the executor has not shut down.
  /// Returns `false` if already shutting down.
  bool submit(std::function<void()> work);

  /// Stops accepting new jobs and waits for all queued + active jobs to finish.
  void drain(int waitTimeoutMs = -1);

  /// Stops accepting new jobs, cancels queued jobs, marks `aliveToken` false,
  /// and waits for all in-flight jobs to finish.
  void shutdown(int waitTimeoutMs = -1);

  int maxThreadCount() const { return m_pool.maxThreadCount(); }

private:
  std::atomic<bool> m_accepting{true};
  AliveToken m_alive;
  QThreadPool m_pool;
};

} // namespace chaft::desktop
