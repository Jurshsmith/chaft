#include <cerrno>
#include <chrono>
#include <cstdlib>
#include <cstring>
#include <dirent.h>
#include <fcntl.h>
#include <limits>
#include <signal.h>
#include <spawn.h>
#include <string>
#include <sys/stat.h>
#include <sys/wait.h>
#include <thread>
#include <unistd.h>
#include <vector>

extern "C" char **environ;

namespace {

bool isAbsoluteCleanAppOrDirPath(const std::string &path) {
  if (path.empty() || path.front() != '/') {
    return false;
  }
  size_t pos = 1;
  while (pos <= path.size()) {
    const size_t next = path.find('/', pos);
    const std::string segment = (next == std::string::npos)
                                    ? path.substr(pos)
                                    : path.substr(pos, next - pos);
    if (segment == "..") {
      return false;
    }
    if (next == std::string::npos) {
      break;
    }
    pos = next + 1;
  }
  return true;
}

bool endsWithApp(const std::string &path) {
  constexpr const char kSuffix[] = ".app";
  constexpr size_t kSuffixLen = sizeof(kSuffix) - 1;
  return path.size() > kSuffixLen &&
         path.compare(path.size() - kSuffixLen, kSuffixLen, kSuffix) == 0;
}

std::string parentDirectory(const std::string &path) {
  const size_t slash = path.find_last_of('/');
  if (slash == std::string::npos) {
    return {};
  }
  if (slash == 0) {
    return "/";
  }
  return path.substr(0, slash);
}

bool isPathAncestorOrEqual(const std::string &ancestor,
                           const std::string &candidate) {
  if (ancestor == candidate) {
    return true;
  }
  if (ancestor == "/") {
    return !candidate.empty() && candidate.front() == '/';
  }
  return candidate.size() > ancestor.size() &&
         candidate.compare(0, ancestor.size(), ancestor) == 0 &&
         candidate[ancestor.size()] == '/';
}

bool removeTreeNoFollow(const std::string &path) {
  struct stat st{};
  if (::lstat(path.c_str(), &st) != 0) {
    return errno == ENOENT;
  }
  if (!S_ISDIR(st.st_mode)) {
    return ::unlink(path.c_str()) == 0 || errno == ENOENT;
  }
  DIR *dir = ::opendir(path.c_str());
  if (dir == nullptr) {
    return false;
  }
  bool ok = true;
  while (struct dirent *entry = ::readdir(dir)) {
    if (std::strcmp(entry->d_name, ".") == 0 ||
        std::strcmp(entry->d_name, "..") == 0) {
      continue;
    }
    const std::string child = path + "/" + entry->d_name;
    if (!removeTreeNoFollow(child)) {
      ok = false;
    }
  }
  ::closedir(dir);
  if (!ok) {
    return false;
  }
  return ::rmdir(path.c_str()) == 0 || errno == ENOENT;
}

bool parsePositivePid(const char *raw, pid_t *outPid) {
  if (raw == nullptr || *raw == '\0') {
    return false;
  }
  errno = 0;
  char *end = nullptr;
  const long long parsed = std::strtoll(raw, &end, 10);
  if (errno != 0 || end == raw || *end != '\0' || parsed <= 1 ||
      parsed > std::numeric_limits<pid_t>::max()) {
    return false;
  }
  *outPid = static_cast<pid_t>(parsed);
  return true;
}

bool parseWaitTimeoutMs(const char *raw, int *outMs) {
  if (raw == nullptr || *raw == '\0') {
    return false;
  }
  errno = 0;
  char *end = nullptr;
  const long long parsed = std::strtoll(raw, &end, 10);
  if (errno != 0 || end == raw || *end != '\0' || parsed < 100 ||
      parsed > 120000) {
    return false;
  }
  *outMs = static_cast<int>(parsed);
  return true;
}

bool waitForProcessExit(pid_t pid, int timeoutMs) {
  const auto deadline =
      std::chrono::steady_clock::now() + std::chrono::milliseconds(timeoutMs);
  while (true) {
    if (::kill(pid, 0) != 0) {
      return errno == ESRCH;
    }
    if (std::chrono::steady_clock::now() >= deadline) {
      return false;
    }
    std::this_thread::sleep_for(std::chrono::milliseconds(50));
  }
}

bool isResultPath(const std::string &path) {
  constexpr auto prefix = "update-install-";
  constexpr auto suffix = ".result";
  if (!isAbsoluteCleanAppOrDirPath(path)) {
    return false;
  }
  const auto name = path.substr(path.rfind('/') + 1);
  if (name.size() != std::strlen(prefix) + 36 + std::strlen(suffix) ||
      !name.starts_with(prefix) || !name.ends_with(suffix)) {
    return false;
  }
  const auto id = name.substr(std::strlen(prefix), 36);
  for (size_t index = 0; index < id.size(); ++index) {
    const char ch = id[index];
    if (index == 8 || index == 13 || index == 18 || index == 23) {
      if (ch != '-') {
        return false;
      }
    } else if (!(ch >= '0' && ch <= '9') && !(ch >= 'a' && ch <= 'f')) {
      return false;
    }
  }
  return true;
}

void writeResult(const std::string &path, const char *outcome) {
  if (path.empty()) {
    return;
  }
  const auto tempPath = path + ".tmp";
  const int fd = ::open(tempPath.c_str(), O_WRONLY | O_CREAT | O_EXCL, 0600);
  if (fd < 0) {
    return;
  }
  const auto size = std::strlen(outcome);
  const bool written =
      ::write(fd, outcome, size) == static_cast<ssize_t>(size) && ::fsync(fd) == 0;
  ::close(fd);
  if (!written || ::rename(tempPath.c_str(), path.c_str()) != 0) {
    ::unlink(tempPath.c_str());
  }
}

bool reopenApp(const std::string &targetApp) {
  pid_t launchedPid = 0;
  const char *openPath = "/usr/bin/open";
  std::vector<std::string> ownedArgs{openPath, "-n", targetApp};
  std::vector<char *> childArgv{ownedArgs[0].data(), ownedArgs[1].data(),
                                ownedArgs[2].data(), nullptr};
  if (::posix_spawn(&launchedPid, openPath, nullptr, nullptr,
                    childArgv.data(), environ) != 0) {
    return false;
  }
  const auto deadline = std::chrono::steady_clock::now() + std::chrono::seconds(15);
  int result = 0;
  while (std::chrono::steady_clock::now() < deadline) {
    const auto waited = ::waitpid(launchedPid, &result, WNOHANG);
    if (waited == launchedPid) {
      return WIFEXITED(result) && WEXITSTATUS(result) == 0;
    }
    if (waited < 0 && errno != EINTR) {
      return false;
    }
    std::this_thread::sleep_for(std::chrono::milliseconds(50));
  }
  (void)::kill(launchedPid, SIGTERM);
  return false;
}

} // namespace

int main(int argc, char **argv) {
  pid_t parentPid = 0;
  std::string targetApp;
  std::string stagedApp;
  std::string backupApp;
  std::string stagingDir;
  std::string resultPath;
  int waitTimeoutMs = 30000;
  bool relaunch = false;

  for (int i = 1; i < argc; ++i) {
    const std::string arg = argv[i];
    auto needValue = [&](const char *flag) -> const char * {
      if (i + 1 >= argc) {
        return nullptr;
      }
      (void)flag;
      return argv[++i];
    };
    if (arg == "--parent-pid") {
      if (!parsePositivePid(needValue("--parent-pid"), &parentPid)) {
        return 2;
      }
    } else if (arg == "--target-app") {
      const char *v = needValue("--target-app");
      if (v == nullptr) {
        return 2;
      }
      targetApp = v;
    } else if (arg == "--staged-app") {
      const char *v = needValue("--staged-app");
      if (v == nullptr) {
        return 2;
      }
      stagedApp = v;
    } else if (arg == "--backup-app") {
      const char *v = needValue("--backup-app");
      if (v == nullptr) {
        return 2;
      }
      backupApp = v;
    } else if (arg == "--staging-dir") {
      const char *v = needValue("--staging-dir");
      if (v == nullptr) {
        return 2;
      }
      stagingDir = v;
    } else if (arg == "--wait-timeout-ms") {
      if (!parseWaitTimeoutMs(needValue("--wait-timeout-ms"), &waitTimeoutMs)) {
        return 2;
      }
    } else if (arg == "--result") {
      const char *value = needValue("--result");
      if (value == nullptr || !isResultPath(value)) {
        return 2;
      }
      resultPath = value;
    } else if (arg == "--relaunch") {
      relaunch = true;
    } else {
      return 2;
    }
  }

  const auto finish = [&resultPath](const char *outcome, int exitCode) {
    writeResult(resultPath, outcome);
    return exitCode;
  };

  if (parentPid <= 1 || !isAbsoluteCleanAppOrDirPath(targetApp) ||
      !isAbsoluteCleanAppOrDirPath(stagedApp) ||
      !isAbsoluteCleanAppOrDirPath(backupApp) || !endsWithApp(targetApp) ||
      !endsWithApp(stagedApp) || !endsWithApp(backupApp) ||
      isPathAncestorOrEqual(targetApp, stagedApp) ||
      isPathAncestorOrEqual(stagedApp, targetApp) ||
      isPathAncestorOrEqual(targetApp, backupApp) ||
      isPathAncestorOrEqual(backupApp, targetApp) ||
      isPathAncestorOrEqual(stagedApp, backupApp) ||
      isPathAncestorOrEqual(backupApp, stagedApp)) {
    return finish("invalid_paths", 2);
  }

  if (!stagingDir.empty()) {
    if (!isAbsoluteCleanAppOrDirPath(stagingDir) ||
        isPathAncestorOrEqual(stagingDir, targetApp) ||
        isPathAncestorOrEqual(targetApp, stagingDir)) {
      return finish("invalid_paths", 2);
    }
  }

  struct stat targetSt{};
  if (::lstat(targetApp.c_str(), &targetSt) != 0 || S_ISLNK(targetSt.st_mode) ||
      !S_ISDIR(targetSt.st_mode)) {
    return finish("invalid_paths", 2);
  }

  struct stat stagedSt{};
  if (::lstat(stagedApp.c_str(), &stagedSt) != 0 || S_ISLNK(stagedSt.st_mode) ||
      !S_ISDIR(stagedSt.st_mode)) {
    return finish("invalid_paths", 2);
  }
  if (targetSt.st_dev != stagedSt.st_dev) {
    return finish("invalid_paths", 2);
  }

  struct stat backupSt{};
  if (::lstat(backupApp.c_str(), &backupSt) == 0 || errno != ENOENT) {
    return finish("invalid_paths", 2);
  }
  const std::string backupParent = parentDirectory(backupApp);
  struct stat backupParentSt{};
  if (backupParent.empty() ||
      ::lstat(backupParent.c_str(), &backupParentSt) != 0 ||
      S_ISLNK(backupParentSt.st_mode) || !S_ISDIR(backupParentSt.st_mode) ||
      backupParentSt.st_dev != targetSt.st_dev) {
    return finish("invalid_paths", 2);
  }

  if (!waitForProcessExit(parentPid, waitTimeoutMs)) {
    return finish("shutdown_timeout", 3);
  }

  if (::rename(targetApp.c_str(), backupApp.c_str()) != 0) {
    return finish("replace_failed", 4);
  }

  if (::rename(stagedApp.c_str(), targetApp.c_str()) != 0) {
    const bool rolledBack = ::rename(backupApp.c_str(), targetApp.c_str()) == 0;
    return rolledBack ? finish("replace_failed", 5) : finish("rollback_failed", 6);
  }

  (void)removeTreeNoFollow(backupApp);
  if (!stagingDir.empty()) {
    (void)removeTreeNoFollow(stagingDir);
  }

  if (relaunch && !reopenApp(targetApp)) {
    return finish("relaunch_failed", 7);
  }
  return finish("installed", 0);
}
