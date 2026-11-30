cmake_minimum_required(VERSION 3.28)

if(APPLE AND NOT DEFINED CMAKE_OSX_DEPLOYMENT_TARGET AND NOT CHAFT_QT_POLICY STREQUAL "developer")
    set(CMAKE_OSX_DEPLOYMENT_TARGET "12.0" CACHE STRING "Minimum macOS deployment target")
endif()

project(Chaft VERSION 0.1.0 LANGUAGES CXX)

include(CTest)

add_subdirectory(apps/desktop-qt)
