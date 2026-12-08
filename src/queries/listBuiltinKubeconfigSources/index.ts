import { queryOptions } from "@tanstack/react-query";
import listBuiltinKubeconfigSources from "../../api/listBuiltinKubeconfigSources";

export default function listBuiltinKubeconfigSourcesQuery() {
    return queryOptions({
        queryKey: ['listBuiltinKubeconfigSources'],
        queryFn: listBuiltinKubeconfigSources,
    });
}
