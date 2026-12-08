import { queryOptions } from "@tanstack/react-query";
import listKubeconfigProviders from "../../api/listKubeconfigProviders";

export default function listKubeconfigProvidersQuery() {
    return queryOptions({
        queryKey: ['listKubeconfigProviders'],
        queryFn: listKubeconfigProviders,
    });
}
