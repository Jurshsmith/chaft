#include "async/RuntimeExecutor.h"

#include <QRunnable>

#include <algorithm>
#include <utility>

namespace chaft::desktop {

namespace {

class LambdaRunnable final : public QRunnable {
public:
  LambdaRunnable(RuntimeExecutor::AliveToken alive, std::function<void()> work)
      : m_alive(std::move(alive)), m_work(std::move(work)) {
    setAutoDelete(true);
  }

  void run() override {
    if (!m_alive->load(std::memory_order_acquire)) {
      return;
    }
    if (m_work) {
      m_work();
    }
  }

private:
  RuntimeExecutor::AliveToken m_alive;
  std::function<void()> m_work;
};

} // namespace

RuntimeExecutor::RuntimeExecutor(int maxThreads)
    : m_alive(std::make_shared<std::atomic<bool>>(true)) {
  m_pool.setMaxThreadCount(std::max(1, maxThreads));
  m_pool.setExpiryTimeout(30000);
}

RuntimeExecutor::~RuntimeExecutor() { shutdown(); }

bool RuntimeExecutor::submit(std::function<void()> work) {
  if (!m_accepting.load(std::memory_order_acquire) || !work) {
    return false;
  }
  m_pool.start(new LambdaRunnable(m_alive, std::move(work)));
  return true;
}

void RuntimeExecutor::drain(int waitTimeoutMs) {
  m_accepting.store(false, std::memory_order_release);
  m_pool.waitForDone(waitTimeoutMs);
  m_alive->store(false, std::memory_order_release);
}

void RuntimeExecutor::shutdown(int waitTimeoutMs) {
  m_accepting.store(false, std::memory_order_release);
  m_alive->store(false, std::memory_order_release);
  m_pool.clear();
  m_pool.waitForDone(waitTimeoutMs);
}

} // namespace chaft::desktop
