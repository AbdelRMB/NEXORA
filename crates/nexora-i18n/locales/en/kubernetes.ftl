kubernetes-context = Context
kubernetes-choose = Choose a context
kubernetes-chooseHint = NEXORA only contacts a cluster once you choose its context.
kubernetes-current = { $name } (current)
kubernetes-readOnly = Read only, through kubectl
kubernetes-refresh = Refresh
kubernetes-again = Try again
kubernetes-search = Filter the pods
kubernetes-pods = Pods
kubernetes-noPod = No pod
kubernetes-noMatch = No pod matches
kubernetes-noContext = No context
kubernetes-noContextHint = Add a cluster to the configuration of kubectl, then come back to this page.
kubernetes-oneNamespace = You may not list every namespace: these are the pods of the namespace of the context.
kubernetes-more =
    { $count ->
        [one] { $count } more pod: filter to find it.
       *[other] { $count } more pods: filter to find them.
    }
kubernetes-restarts =
    { $count ->
        [one] { $count } restart
       *[other] { $count } restarts
    }
kubernetes-health-failing = Failing
kubernetes-health-starting = Starting
kubernetes-health-stopping = Stopping
kubernetes-health-running = Running
kubernetes-health-done = Finished
kubernetes-logs = Logs
kubernetes-logsBefore = Logs before the last restart
kubernetes-logsOf = Logs of { $name }
kubernetes-logsBeforeOf = Logs of { $name } before its last restart
kubernetes-logsAgain = Read the logs again
kubernetes-logsClose = Close the logs
kubernetes-logsEmpty = This pod has written nothing.
