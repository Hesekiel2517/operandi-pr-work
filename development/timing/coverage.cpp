#include <cstdio>
#include <cstring>
#include <string>
#include <map>
#include <set>
#include <algorithm>
struct Totals {long triangles=0, items=0, uniform_tris=0, uniform_items=0;};
struct Groups {
    std::map<std::string, Totals> totals;
    std::set<std::string> used;
    long tris=0;
    void flush(){
        for(const auto &m:used){
            auto &n=totals[m];
            n.triangles+=tris;
            ++n.items;
            if(used.size()==1){n.uniform_tris+=tris;++n.uniform_items;}
        }
        used.clear();
        tris=0;
    }
    void report(){
        flush();
        auto it=std::max_element(totals.begin(),totals.end(),[](const auto&a,const auto&b){return a.second.triangles<b.second.triangles;});
        if(it!=totals.end()){
            auto n=it->second;
            std::printf("affected triangles: %ld, meshes: %ld; single-tag triangles: %ld, meshes: %ld\n",n.triangles,n.items,n.uniform_tris,n.uniform_items);
        }
    }
};
int main(int argc,char **argv){
    if(argc!=2)return 1;
    FILE*f=std::fopen(argv[1],"r");
    if(!f)return 2;
    Groups object,group;
    std::string tag;
    char* line=nullptr;size_t cap=0;
    long sum=0;
    while(getline(&line,&cap,f)>0){
        if((line[0]=='o'||line[0]=='g') && (line[1]==' '||line[1]=='\t')){
            if(line[0]=='o')object.flush();
            group.flush();
        }else if(!std::strncmp(line,"usemtl ",7)) {
            line[std::strcspn(line,"\r\n")]=0;
            tag=line+7;
        }else if(line[0]=='f'&&(line[1]==' '||line[1]=='\t')){
            int count=0;
            bool white=true;
            for(char *p=line+1;*p;p++){
                bool w=static_cast<unsigned char>(*p)<=' ';
                if(white&&!w)++count;
                white=w;
            }
            object.used.insert(tag);group.used.insert(tag);
            sum+=count-2; object.tris+=count-2; group.tris+=count-2;
        }
    }
    std::printf("total triangles: %ld\n",sum);
    object.report();group.report();
    std::fclose(f);std::free(line);
}
